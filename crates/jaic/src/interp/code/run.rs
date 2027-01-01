//! The dispatch loop that executes a procedure's ops.
use super::super::arith::divide_64;
use super::super::{Frame, Interp, Res, Trap, TrapKind, bin_total, cmp_shifted, mask};
use super::op::{Code, Cursor, NO_LOC, Op, Values};
use crate::ir::{self, Term, Ty, UnOp};
use crate::program_memory::HostAddr;
use crate::program_memory::Registers;

/// How `run_ops` stopped.
enum Flow {
    /// The procedure returned this many results, at the start of its registers.
    Returned(u32),
    /// Whether to watch blocks changed: go on at this op with the other loop.
    Switch(usize),
}

impl Interp {
    /// Bytes of bulk work (a block handed out and cleared, a copy or a fill) that cost one step of
    /// the execution budget. A loop that asks for a gigabyte a turn is minutes of work for a few
    /// steps otherwise.
    const BYTES_PER_STEP: u64 = 1024;

    /// The trap for a budget that ran out. It names the limit when each evaluation has one.
    #[cold]
    fn budget_trap<T>(&mut self) -> Res<T> {
        self.budget_traps += 1;
        let message = match self.eval_steps {
            Some(limit) => format!("execution budget exhausted ({limit} steps)"),
            None => "execution budget exhausted".to_string(),
        };
        self.trap_of(TrapKind::BudgetExhausted, message)
    }

    /// Does anything need to look at each basic block as it is entered, or at the memory
    /// loads read (a note watch)?
    #[inline(always)]
    fn watches_blocks(&self) -> bool {
        self.block_preempt
            || self.profile.is_some()
            || self.lines.is_some()
            || self.note_watch.is_some()
    }

    /// Make `loc` the location in effect at op `op` of `code`, if it has one.
    #[cold]
    fn sync_loc(&mut self, code: &Code, op: usize) {
        if let Some(loc) = code.loc_at(op) {
            self.loc = Some(loc);
        }
    }

    /// `trap`, which op `op` raised, at the location it ran at.
    #[cold]
    fn located(&mut self, mut trap: Trap, code: &Code, op: usize) -> Trap {
        self.sync_loc(code, op);
        trap.loc = self.loc;
        trap
    }

    /// `trap`, which the call at op `op` ended with. A thread that suspends goes on there.
    #[cold]
    fn leaving(&mut self, trap: Trap, op: usize) -> Trap {
        if trap.suspends_frames() {
            self.suspend_at = Some(op);
        }

        trap
    }

    /// One step of the execution budget: a loop's back-edge, a call or a switch. Every infinite
    /// run passes one, so the budget is charged there and not on every block, and native
    /// threads take turns there. The common case is a decrement; every 1024th step (and an
    /// empty budget) takes `tick_slow`. `at`: the op of a back-edge.
    #[inline(always)]
    fn tick(&mut self, at: Option<(&Code, usize)>) -> Res<()> {
        // Raised while a C thread that called a thunk waits for the baton, and for good once
        // the program has threads of its own that take turns.
        if self.baton_wanted.load(std::sync::atomic::Ordering::Relaxed) {
            self.offer_baton(at)?;
        }

        match self.step_budget.as_mut() {
            Some(left) if *left & 1023 != 0 => {
                *left -= 1;
                Ok(())
            }
            Some(_) => self.tick_slow(),
            None => Ok(()),
        }
    }

    /// Offer the baton to another thread: to a waiting one when this is the only interpreted
    /// thread, else to the next one every `PREEMPT_TICKS` steps, so that busy-waiting on an
    /// atomic makes progress. With one thread the flag goes down once no thread waits, so the
    /// steps after cost one load. Cooperative threads switch between blocks (`enter_block`).
    #[cold]
    #[inline(never)]
    #[cfg_attr(
        target_arch = "wasm32",
        expect(unused_variables, reason = "the browser build has one thread")
    )]
    fn offer_baton(&mut self, at: Option<(&Code, usize)>) -> Res<()> {
        #[cfg(not(target_arch = "wasm32"))]
        if !self.multi {
            if self.baton_requested() {
                self.preempt()?;
            } else {
                self.baton_wanted
                    .store(false, std::sync::atomic::Ordering::Release);
            }
        } else if self.preemption_due() {
            // Whoever lists this thread's stack while it waits sees where it is.
            if let Some((code, op)) = at {
                self.sync_loc(code, op);
            }

            self.yield_now()?;
        }

        Ok(())
    }

    #[cold]
    #[inline(never)]
    fn tick_slow(&mut self) -> Res<()> {
        if let Some(left) = self.step_budget.as_mut() {
            if *left == 0 {
                match self.host.refill_budget() {
                    Some(more) => *left = more,
                    None => return self.budget_trap(),
                }
            }

            *left -= 1;
        }

        if self.host.stop_requested() {
            return self.trap_of(TrapKind::Stopped, "checking stopped");
        }

        Ok(())
    }

    /// Charges the budget for `bytes` of bulk work: one step per `BYTES_PER_STEP`. Traps like a
    /// loop that ran too long when the budget cannot cover it.
    pub(crate) fn charge_bytes(&mut self, bytes: u64) -> Res<()> {
        let mut owed = bytes / Self::BYTES_PER_STEP;

        if owed == 0 || self.step_budget.is_none() {
            return Ok(());
        }

        while let Some(left) = self.step_budget.as_mut() {
            if *left >= owed {
                *left -= owed;

                return Ok(());
            }

            owed -= *left;
            *left = 0;

            match self.host.refill_budget() {
                Some(more) => *left = more,
                None => return self.budget_trap(),
            }
        }

        Ok(())
    }

    /// What entering a block costs when `watches_blocks`: the execution budget, a chance for
    /// other threads to run, and the profile counts.
    #[inline(never)]
    fn enter_block(
        &mut self,
        program: &ir::Program,
        func: &ir::Func,
        code: &Code,
        block: usize,
    ) -> Res<()> {
        let b = &code.blocks[block];

        // Where the block starts is looked up only when it is needed: a thread switch saves it,
        // and a suspension reports it.
        if self.block_preempt
            && let Some(loc) = b.loc
        {
            self.loc = Some(loc);
        }

        if self.block_preempt
            && let Err(trap) = self.inline_preempt(program)
        {
            if trap.kind == Some(TrapKind::Suspended) {
                self.suspend_at = Some(b.start as usize);
            }

            return Err(trap);
        }

        if let Some(lines) = self.lines.as_mut() {
            lines.hit(func, block);
        }

        if let Some(counts) = self.profile.as_mut() {
            let ir_block = &func.blocks[block];

            self.frame_blocks += 1;
            self.frame_insts += ir_block.insts.len() as u64;
            counts.block(ir_block, &code.ops[b.start as usize..b.end as usize]);
        }

        Ok(())
    }

    /// Runs `frame.code` (made from `func`) in a frame at `stack_base` whose registers start
    /// at `regs`, and returns how many results it left at the start of them. `start`: the op
    /// to continue at (a resumed thread, see `threads_inline.rs`) instead of the entry. A
    /// thread that suspends records where in `Interp::suspend_at`.
    pub(in crate::interp) fn run_code(
        &mut self,
        program: &ir::Program,
        func: &ir::Func,
        frame: &Frame,
        stack_base: HostAddr,
        regs: Registers,
        start: Option<usize>,
    ) -> Res<u32> {
        // A call is a step of the budget (recursion has no back-edge); a resumed run is not new.
        if start.is_none() {
            self.tick(None)?;

            // The frame is entered, so it can be saved like those of its callers.
            if cfg!(target_arch = "wasm32")
                && self.depth - self.host_floor > super::super::HOST_CALLS
            {
                self.suspend_at = Some(0);

                return Err(Trap::new("calls unwound")
                    .at(self.loc)
                    .of_kind(Some(TrapKind::Unwound)));
            }
        }

        let mut at = start;
        let mut watched = self.watches_blocks();

        loop {
            let flow = if watched {
                self.run_ops::<true>(program, func, frame, stack_base, regs, at)
            } else {
                self.run_ops::<false>(program, func, frame, stack_base, regs, at)
            };
            let flow = match flow {
                Ok(flow) => flow,
                Err(trap) if self.debugging() => return Err(self.debug_trap(program, trap)),
                Err(trap) => return Err(trap),
            };

            match flow {
                Flow::Returned(n) => return Ok(n),
                Flow::Switch(pc) => {
                    watched = !watched;
                    at = Some(pc);
                }
            }
        }
    }

    /// The dispatch loop. `WATCH`: look at each block as it is entered (`enter_block`).
    ///
    /// `build` checked every register an op names against `frame.code.regs`, which
    /// `Interp::enter` made room for at `regs`, and every frame offset against the frame's slots
    /// at `stack_base`, which the interpreter stack keeps mapped while the frame runs.
    #[expect(
        clippy::too_many_lines,
        reason = "one match over every op keeps the cursor and the register accessors in locals; \
                  a call per op group would cost a spill and a call on the hottest path"
    )]
    fn run_ops<const WATCH: bool>(
        &mut self,
        program: &ir::Program,
        func: &ir::Func,
        frame: &Frame,
        stack_base: HostAddr,
        regs: Registers,
        start: Option<usize>,
    ) -> Res<Flow> {
        let code = &frame.code;
        let get = |i: u32| regs.get(i);
        let set = |i: u32, v: u64| regs.set(i, v);
        let memory = self.memory();
        let swap = self.swap_bytes;
        let in_order = move |ty: Ty, v: u64| {
            if swap {
                super::super::memory::swap_scalar(ty, v)
            } else {
                v
            }
        };
        // `specialize` gave every frame access an integer type: a pointer is as wide as the
        // target's.
        let load_frame =
            |ty: Ty, off: u32| in_order(ty, memory.load(ty, stack_base + u64::from(off)));
        let store_frame = |ty: Ty, off: u32, v: u64| {
            memory.store(ty, stack_base + u64::from(off), in_order(ty, v));
        };
        let checks = self.frame_checks();
        // A resumed run has done its block's entry already.
        let (start, mut entered) = match start {
            Some(pc) => (pc, true),
            None => (0, false),
        };

        let mut cursor = Cursor::new(&code.ops, start);

        // An op that fails reports where it ran, which only the failure path looks up.
        macro_rules! tri {
            ($e:expr) => {
                match $e {
                    Ok(v) => v,
                    Err(trap) => return Err(self.located(trap, code, cursor.index())),
                }
            };
        }

        // A load or store that nothing is wrong with, or one that is looked at closely.
        macro_rules! load {
            ($ty:expr, $addr:expr) => {{
                let (ty, addr) = (self.addresses().int_ty($ty), $addr);

                if self.plainly_readable(&checks, addr) {
                    in_order(ty, memory.load(ty, self.host_addr(addr)))
                } else {
                    tri!(self.load_checked(ty, addr))
                }
            }};
        }

        macro_rules! store {
            ($ty:expr, $addr:expr, $value:expr $(,)?) => {{
                let (ty, addr, value) = (self.addresses().int_ty($ty), $addr, $value);

                if self.plainly_writable(&checks, addr) {
                    memory.store(ty, self.host_addr(addr), in_order(ty, value));
                } else {
                    tri!(self.store_checked(ty, addr, value));
                }
            }};
        }

        loop {
            self.assert_frame_checks(&checks);

            if WATCH {
                let block = code.block_at[cursor.index()];

                if block != 0 && !entered {
                    tri!(self.enter_block(program, func, code, block as usize - 1));
                }

                entered = false;
            }

            let place = cursor.place();
            let op = cursor.op();

            // The index of this op, for the paths that report or save it.
            macro_rules! here {
                () => {
                    cursor.index_of(place)
                };
            }

            // Taking a jump: a backward one is a loop's back-edge, which the budget charges.
            macro_rules! goto {
                ($target:expr) => {{
                    if cursor.jump($target as usize, place)
                        && let Err(trap) = self.tick(Some((code, here!())))
                    {
                        return Err(self.located(trap, code, here!()));
                    }
                }};
            }

            // A load or copy that may touch a watched note's text (`note_watch.rs`): only the
            // loop that watches blocks looks, so an unwatched run pays nothing.
            macro_rules! watch {
                ($addr:expr, $len:expr) => {
                    if WATCH && self.near_note($addr, $len) {
                        self.sync_loc(code, here!());
                        self.note_read($addr, $len);
                    }
                };
            }

            match *op {
                Op::Line {
                    file,
                    line,
                    col,
                    first,
                } => {
                    if let Err(trap) =
                        self.debug_line(program, (file, line, col), first, stack_base)
                    {
                        return Err(self.located(trap, code, here!()));
                    }
                }
                Op::Const {
                    dst,
                    value,
                } => set(dst, value),
                Op::Mov {
                    dst,
                    src,
                } => set(dst, get(src)),
                Op::Ext {
                    dst,
                    src,
                    mask,
                } => set(dst, get(src) & mask as u64),
                Op::FrameAddr {
                    dst,
                    off,
                } => set(dst, self.program_addr(stack_base) + off),
                Op::Add {
                    dst,
                    a,
                    b,
                } => set(dst, get(a).wrapping_add(get(b))),
                Op::AddScaled {
                    dst,
                    a,
                    b,
                    scale,
                } => set(dst, get(a).wrapping_add(get(b).wrapping_mul(scale as u64))),
                Op::AddImm {
                    dst,
                    a,
                    imm,
                } => set(dst, get(a).wrapping_add(imm as i64 as u64)),
                Op::AddImmThenAddImm {
                    dst,
                    a,
                    imm,
                } => {
                    set(dst, get(a).wrapping_add(imm as i64 as u64));

                    let Op::AddImm {
                        dst,
                        a,
                        imm,
                    } = *cursor.second()
                    else {
                        unreachable!("`fuse` pairs an add with an add")
                    };

                    set(dst, get(a).wrapping_add(imm as i64 as u64));
                }
                Op::BoundsThenAddScaled {
                    index,
                    count,
                } => {
                    let (index, count) = (get(index), get(count));

                    if (index as i64) < 0 || (index as i64) >= count as i64 {
                        self.sync_loc(code, here!());
                        return self.check_trap(ir::CheckReason::Bounds, index, count);
                    }

                    let Op::AddScaled {
                        dst,
                        a,
                        b,
                        scale,
                    } = *cursor.second()
                    else {
                        unreachable!("`fuse` pairs a check with an address")
                    };

                    set(dst, get(a).wrapping_add(get(b).wrapping_mul(scale as u64)));
                }
                Op::LoadFrame64ThenAddScaled {
                    dst,
                    off,
                } => {
                    set(dst, load_frame(Ty::I64, off));

                    let Op::AddScaled {
                        dst,
                        a,
                        b,
                        scale,
                    } = *cursor.second()
                    else {
                        unreachable!("`fuse` pairs a load with an address")
                    };

                    set(dst, get(a).wrapping_add(get(b).wrapping_mul(scale as u64)));
                }
                Op::AddScaledThenLoad8 {
                    dst,
                    a,
                    b,
                    scale,
                } => {
                    set(dst, get(a).wrapping_add(get(b).wrapping_mul(scale as u64)));

                    let Op::Load8 {
                        dst,
                        base,
                        off,
                    } = *cursor.second()
                    else {
                        unreachable!("`fuse` pairs an address with a load")
                    };

                    let addr = get(base).wrapping_add(off as i64 as u64);

                    watch!(addr, 1);
                    set(dst, load!(Ty::I8, addr));
                }
                Op::Load64ThenLoad64 {
                    dst,
                    base,
                    off,
                } => {
                    let addr = get(base).wrapping_add(off as i64 as u64);

                    watch!(addr, 8);
                    set(dst, load!(Ty::I64, addr));

                    let Op::Load64 {
                        dst,
                        base,
                        off,
                    } = *cursor.second()
                    else {
                        unreachable!("`fuse` pairs a load with a load")
                    };

                    let addr = get(base).wrapping_add(off as i64 as u64);

                    watch!(addr, 8);
                    set(dst, load!(Ty::I64, addr));
                }
                Op::BoundsThenLoadFrame64 {
                    index,
                    count,
                } => {
                    let (index, count) = (get(index), get(count));

                    if (index as i64) < 0 || (index as i64) >= count as i64 {
                        self.sync_loc(code, here!());
                        return self.check_trap(ir::CheckReason::Bounds, index, count);
                    }

                    let Op::LoadFrame64 {
                        dst,
                        off,
                    } = *cursor.second()
                    else {
                        unreachable!("`fuse` pairs a check with a load")
                    };

                    set(dst, load_frame(Ty::I64, off));
                }
                Op::LoadFrame64ThenBounds {
                    dst,
                    off,
                } => {
                    set(dst, load_frame(Ty::I64, off));

                    let Op::BoundsCheck {
                        index,
                        count,
                    } = *cursor.second()
                    else {
                        unreachable!("`fuse` pairs a load with a check")
                    };

                    let (index, count) = (get(index), get(count));

                    if (index as i64) < 0 || (index as i64) >= count as i64 {
                        self.sync_loc(code, here!());
                        return self.check_trap(ir::CheckReason::Bounds, index, count);
                    }
                }
                Op::Sub {
                    dst,
                    a,
                    b,
                } => set(dst, get(a).wrapping_sub(get(b))),
                Op::Mul {
                    dst,
                    a,
                    b,
                } => set(dst, get(a).wrapping_mul(get(b))),
                Op::MulImm {
                    dst,
                    a,
                    imm,
                } => set(dst, get(a).wrapping_mul(imm as i64 as u64)),
                Op::Bin {
                    op,
                    ty,
                    dst,
                    a,
                    b,
                } => set(dst, bin_total(op, ty, get(a), get(b))),
                Op::SDivImm {
                    dst,
                    a,
                    imm,
                } => set(dst, (get(a) as i64).wrapping_div(imm as i64) as u64),
                Op::SRemImm {
                    dst,
                    a,
                    imm,
                } => set(dst, (get(a) as i64).wrapping_rem(imm as i64) as u64),
                Op::UDivImm {
                    dst,
                    a,
                    imm,
                } => set(dst, get(a) / (imm as i64 as u64)),
                Op::URemImm {
                    dst,
                    a,
                    imm,
                } => set(dst, get(a) % (imm as i64 as u64)),
                Op::Div {
                    op,
                    ty,
                    dst,
                    a,
                    b,
                } => match divide_64(op, ty, get(a), get(b)) {
                    Ok(v) => set(dst, v),
                    Err(_) => tri!(self.divide_by_zero()),
                },
                Op::DivImm {
                    op,
                    ty,
                    dst,
                    a,
                    imm,
                } => match divide_64(op, ty, get(a), mask(ty, imm as i64 as u64)) {
                    Ok(v) => set(dst, v),
                    Err(_) => tri!(self.divide_by_zero()),
                },
                Op::BinImm {
                    op,
                    ty,
                    dst,
                    a,
                    imm,
                } => set(dst, bin_total(op, ty, get(a), mask(ty, imm as i64 as u64))),
                Op::Un {
                    op,
                    ty,
                    dst,
                    a,
                } => {
                    let x = get(a);

                    set(
                        dst,
                        match op {
                            UnOp::Neg => mask(ty, x.wrapping_neg()),
                            UnOp::Not => mask(ty, !x),
                            UnOp::FNeg => {
                                if ty == Ty::F32 {
                                    (-f32::from_bits(x as u32)).to_bits() as u64
                                } else {
                                    (-f64::from_bits(x)).to_bits()
                                }
                            }
                        },
                    );
                }
                Op::Cmp {
                    op,
                    shift,
                    dst,
                    a,
                    b,
                } => set(dst, cmp_shifted(op, shift, get(a), get(b)) as u64),
                Op::CmpImm {
                    op,
                    shift,
                    dst,
                    a,
                    imm,
                } => set(
                    dst,
                    cmp_shifted(op, shift, get(a), imm as i64 as u64) as u64,
                ),
                Op::Conv {
                    op,
                    from,
                    to,
                    dst,
                    src,
                } => set(dst, super::super::conv(op, from, to, get(src))),
                Op::GlobalAddr {
                    dst,
                    global,
                    off,
                } => set(
                    dst,
                    tri!(self.global_addr(program, global)).wrapping_add(off as i64 as u64),
                ),
                Op::ForeignAddr {
                    dst,
                    foreign,
                } => set(dst, tri!(self.foreign_addr(program, foreign))),
                Op::ProcAddr {
                    dst,
                    func,
                } => set(dst, self.proc_value(program, func)),
                Op::Load {
                    ty,
                    dst,
                    base,
                    off,
                } => {
                    let addr = get(base).wrapping_add(off as i64 as u64);

                    watch!(addr, ty.size(self.data_layout()));
                    set(dst, load!(ty, addr));
                }
                Op::LoadFrame {
                    ty,
                    dst,
                    off,
                } => set(dst, load_frame(ty, off)),
                Op::Store {
                    ty,
                    base,
                    off,
                    value,
                } => store!(ty, get(base).wrapping_add(off as i64 as u64), get(value)),
                Op::StoreFrame {
                    ty,
                    off,
                    value,
                } => store_frame(ty, off, get(value)),
                Op::StoreImm {
                    ty,
                    base,
                    off,
                    imm,
                } => store!(
                    ty,
                    get(base).wrapping_add(off as i64 as u64),
                    imm as i64 as u64,
                ),
                Op::StoreFrameImm {
                    ty,
                    off,
                    imm,
                } => store_frame(ty, off, imm as i64 as u64),
                Op::Load8 {
                    dst,
                    base,
                    off,
                } => {
                    let addr = get(base).wrapping_add(off as i64 as u64);

                    watch!(addr, 1);
                    set(dst, load!(Ty::I8, addr));
                }
                Op::Load32 {
                    dst,
                    base,
                    off,
                } => {
                    let addr = get(base).wrapping_add(off as i64 as u64);

                    watch!(addr, 4);
                    set(dst, load!(Ty::I32, addr));
                }
                Op::Load64 {
                    dst,
                    base,
                    off,
                } => {
                    let addr = get(base).wrapping_add(off as i64 as u64);

                    watch!(addr, 8);
                    set(dst, load!(Ty::I64, addr));
                }
                Op::LoadFrame8 {
                    dst,
                    off,
                } => set(dst, load_frame(Ty::I8, off)),
                Op::LoadFrame32 {
                    dst,
                    off,
                } => set(dst, load_frame(Ty::I32, off)),
                Op::LoadFrame64 {
                    dst,
                    off,
                } => set(dst, load_frame(Ty::I64, off)),
                Op::Store8 {
                    base,
                    off,
                    value,
                } => store!(
                    Ty::I8,
                    get(base).wrapping_add(off as i64 as u64),
                    get(value),
                ),
                Op::Store32 {
                    base,
                    off,
                    value,
                } => store!(
                    Ty::I32,
                    get(base).wrapping_add(off as i64 as u64),
                    get(value),
                ),
                Op::Store64 {
                    base,
                    off,
                    value,
                } => store!(
                    Ty::I64,
                    get(base).wrapping_add(off as i64 as u64),
                    get(value),
                ),
                Op::StoreFrame8 {
                    off,
                    value,
                } => store_frame(Ty::I8, off, get(value)),
                Op::StoreFrame32 {
                    off,
                    value,
                } => store_frame(Ty::I32, off, get(value)),
                Op::StoreFrame64 {
                    off,
                    value,
                } => store_frame(Ty::I64, off, get(value)),
                Op::Copy {
                    dst,
                    src,
                    size,
                } => {
                    let (d, s) = (get(dst), get(src));

                    if d < 4096 || s < 4096 {
                        self.sync_loc(code, here!());
                        return self.null_trap("memory copy through a null pointer");
                    }

                    if let Err(trap) = self
                        .check_writable(d, size as usize)
                        .and_then(|()| self.check_readable(s, u64::from(size)))
                    {
                        self.sync_loc(code, here!());
                        return Err(trap.at(self.loc));
                    }

                    watch!(s, u64::from(size));
                    // Both addresses are non-null (checked above) addresses of program memory
                    // that the IR sized `size` bytes.
                    memory.copy(self.host_addr(d), self.host_addr(s), size as usize);
                }
                Op::MemCopy {
                    dst,
                    src,
                    len,
                } => {
                    let (d, s, n) = (get(dst), get(src), get(len));

                    if n > 0 {
                        if d < 4096 || s < 4096 {
                            self.sync_loc(code, here!());
                            return self.null_trap("memcpy through a null pointer");
                        }

                        let Ok(n) = usize::try_from(n) else {
                            self.sync_loc(code, here!());
                            return self.trap("memcpy length exceeds the host address space");
                        };

                        if let Err(trap) = self
                            .check_writable(d, n)
                            .and_then(|()| self.check_readable(s, n as u64))
                        {
                            self.sync_loc(code, here!());
                            return Err(trap.at(self.loc));
                        }

                        watch!(s, n as u64);

                        if let Err(trap) = self.charge_bytes(n as u64) {
                            self.sync_loc(code, here!());
                            return Err(trap.at(self.loc));
                        }

                        // Like a load or store, a copy goes through the program's pointers
                        // directly, so a bad one faults as it would natively.
                        memory.copy(self.host_addr(d), self.host_addr(s), n);
                    }
                }
                Op::WideInt {
                    op,
                    signed,
                    has_result,
                    nargs,
                    at,
                } => {
                    let pool = &code.pool[at as usize..];
                    let mut args = [0u64; 3];

                    for (slot, &reg) in args.iter_mut().zip(&pool[..nargs as usize]) {
                        *slot = get(reg);
                    }

                    let result = tri!(self.wide_int_fast(op, signed, args));

                    if has_result {
                        set(pool[nargs as usize], result);
                    }
                }
                Op::MemSet {
                    dst,
                    value,
                    len,
                } => {
                    let (d, v, n) = (get(dst), get(value), get(len));

                    if n > 0 {
                        if d < 4096 {
                            self.sync_loc(code, here!());
                            return self.null_trap("memset through a null pointer");
                        }

                        let Ok(n) = usize::try_from(n) else {
                            self.sync_loc(code, here!());
                            return self.trap("memset length exceeds the host address space");
                        };

                        if let Err(trap) = self.check_writable(d, n) {
                            self.sync_loc(code, here!());
                            return Err(trap.at(self.loc));
                        }

                        if let Err(trap) = self.charge_bytes(n as u64) {
                            self.sync_loc(code, here!());
                            return Err(trap.at(self.loc));
                        }

                        memory.fill(self.host_addr(d), v as u8, n);
                    }
                }
                Op::Zero {
                    dst,
                    size,
                } => {
                    let d = get(dst);

                    if d < 4096 {
                        self.sync_loc(code, here!());
                        return self.null_trap("memory fill through a null pointer");
                    }

                    if let Err(trap) = self.check_writable(d, size as usize) {
                        self.sync_loc(code, here!());
                        return Err(trap.at(self.loc));
                    }

                    // `d` is non-null (checked above) and addresses `size` writable bytes of
                    // program memory.
                    memory.fill(self.host_addr(d), 0, size as usize);
                }
                Op::Loc {
                    ..
                } => unreachable!("`build` took the location ops out"),
                Op::Call {
                    callee,
                    at,
                    nargs,
                    nrets,
                } => {
                    let pool = &code.pool[at as usize..];

                    if pool[0] != NO_LOC {
                        self.loc = Some(code.locs[pool[0] as usize]);
                    }

                    let result = self.call_by_name(
                        program,
                        regs,
                        &pool[1..],
                        callee,
                        nargs as usize,
                        nrets as usize,
                    );

                    if let Err(trap) = result {
                        return Err(self.leaving(trap, here!()));
                    }

                    if self.watches_blocks() != WATCH {
                        return Ok(Flow::Switch(cursor.next_index()));
                    }
                }
                Op::CallPointer {
                    target,
                    at,
                    nargs,
                    nrets,
                } => {
                    let pool = &code.pool[at as usize..];

                    if pool[0] != NO_LOC {
                        self.loc = Some(code.locs[pool[0] as usize]);
                    }

                    let result = self.call_pointer(
                        program,
                        func,
                        regs,
                        &pool[1..],
                        get(target),
                        nargs as usize,
                        nrets as usize,
                    );

                    if let Err(trap) = result {
                        return Err(self.leaving(trap, here!()));
                    }

                    if self.watches_blocks() != WATCH {
                        return Ok(Flow::Switch(cursor.next_index()));
                    }
                }
                Op::BoundsCheck {
                    index,
                    count,
                } => {
                    let (index, count) = (get(index), get(count));

                    if (index as i64) < 0 || (index as i64) >= count as i64 {
                        self.sync_loc(code, here!());
                        return self.check_trap(ir::CheckReason::Bounds, index, count);
                    }
                }
                Op::Ir {
                    block,
                    inst,
                    loc,
                } => {
                    if loc != NO_LOC {
                        self.loc = Some(code.locs[loc as usize]);
                    }

                    let inst = &func.blocks[block as usize].insts[inst as usize];

                    if let Err(trap) = regs.with(code.regs, |regs| {
                        let mut vals = Values {
                            regs,
                            code,
                        };

                        self.exec_ir(program, inst, &mut vals, frame, stack_base, &func.vals)
                    }) {
                        return Err(self.leaving(trap, here!()));
                    }

                    if self.watches_blocks() != WATCH {
                        return Ok(Flow::Switch(cursor.next_index()));
                    }
                }
                Op::Jump {
                    target,
                } => goto!(target),
                Op::Branch {
                    cond,
                    sense,
                    target,
                } => {
                    if (get(cond) & 0xff != 0) == sense {
                        goto!(target);
                    }
                }
                Op::BranchCmp {
                    op,
                    shift,
                    sense,
                    a,
                    b,
                    target,
                } => {
                    if cmp_shifted(op, shift, get(a), get(b)) == sense {
                        goto!(target);
                    }
                }
                Op::BranchCmpImm {
                    op,
                    shift,
                    sense,
                    a,
                    imm,
                    target,
                } => {
                    if cmp_shifted(op, shift, get(a), imm as i64 as u64) == sense {
                        goto!(target);
                    }
                }
                Op::BranchTest {
                    sense,
                    a,
                    mask,
                    target,
                } => {
                    if (get(a) & mask as i64 as u64 != 0) == sense {
                        goto!(target);
                    }
                }
                Op::Ret0 => return Ok(Flow::Returned(0)),
                Op::Ret1 {
                    src,
                } => {
                    set(0, get(src));
                    return Ok(Flow::Returned(1));
                }
                Op::RetN {
                    at,
                    n,
                } => {
                    let list = &code.pool[at as usize..(at + n) as usize];
                    let mut small = [0u64; 8];

                    if list.len() <= small.len() {
                        for (slot, &r) in small.iter_mut().zip(list) {
                            *slot = get(r);
                        }

                        for (i, &v) in small[..list.len()].iter().enumerate() {
                            set(i as u32, v);
                        }
                    } else {
                        let values: Vec<u64> = list.iter().map(|&r| get(r)).collect();

                        for (i, &v) in values.iter().enumerate() {
                            set(i as u32, v);
                        }
                    }

                    return Ok(Flow::Returned(n));
                }
                Op::Term {
                    block,
                } => match &func.blocks[block as usize].term {
                    Term::Switch {
                        value,
                        ty,
                        cases,
                        default,
                    } => {
                        let v = mask(*ty, get(code.value_reg(value.0)));
                        let target = cases
                            .iter()
                            .find(|(c, _)| mask(*ty, *c) == v)
                            .map_or(default.0, |(_, t)| t.0);

                        goto!(code.blocks[target as usize].start);
                    }
                    Term::Unreachable => {
                        self.sync_loc(code, here!());
                        return self.trap(format!("reached unreachable code in `{}`", func.name));
                    }
                    _ => unreachable!("only switches and unreachable keep their IR ending"),
                },
            }

            cursor.advance();
        }
    }
}
