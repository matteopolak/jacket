//! Call frames, the value stack and the saved execution state of a suspended run.
use super::calls::packed_widths;
use super::host_pages::Committed;
use super::inline::{Inlined, Reach, inline_calls};
use super::{Call, Interp, Res, code, last_error, profile};
use crate::ir::{self, FuncId, Program};
use crate::program_memory::HostAddr;

pub(super) struct Frame {
    pub(super) offsets: Vec<u64>,
    /// Bytes of slots, a multiple of 16.
    pub(super) size: u64,
    /// Largest slot alignment: the frame's absolute start address is a multiple of it, so
    /// `#align 64` locals land aligned (offsets alone only align relative to the frame).
    pub(super) align: u64,
    /// Bytes after the slots for the stack trace node, when the procedure keeps one.
    pub(super) node_size: u64,
    /// The body in the interpreter's form (`code.rs`).
    pub(super) code: code::Code,
    /// The `packed_widths` of the procedure's signature, 0 when they do not fit.
    pub(super) widths: u64,
    /// The procedure with the calls to `inline` procedures built into it, which `code` was made
    /// from (`inline.rs`); `None` when the procedure's own IR was.
    pub(super) built: Option<Box<ir::Func>>,
    /// How many times the procedure was called since it was built for cold code (`Reach::Loops`):
    /// it is built again once it is hot. `u32::MAX` for a frame built for hot code.
    pub(super) calls: std::cell::Cell<u32>,
    /// Whether building the frame again for hot code would build more calls in.
    more: bool,
    /// The procedure's `Stack_Trace_Procedure_Info` (`trace_info`), once made; 0 before.
    pub(super) trace_info: std::cell::Cell<u64>,
}

impl Frame {
    /// The IR `code` was made from: the frame's own when calls were built in, else `func`.
    #[inline(always)]
    pub(super) fn body<'a>(&'a self, func: &'a ir::Func) -> &'a ir::Func {
        self.built.as_deref().unwrap_or(func)
    }

    /// A frame's registers sit after its slots and trace node, on the same stack.
    #[inline(always)]
    pub(super) fn regs(&self, stack_base: HostAddr) -> HostAddr {
        stack_base + self.size + self.node_size
    }
}

/// Preserve the debug poison exactly while copying constant blocks. In an
/// unoptimized compiler, `slice::fill` otherwise executes one Rust iterator step
/// per register on every interpreted call.
#[cfg(debug_assertions)]
pub(super) fn poison_registers(registers: &mut [u64]) {
    const BLOCK: [u64; 32] = [0xdead_beef_dead_beef; 32];

    if registers.len() <= BLOCK.len() {
        registers.copy_from_slice(&BLOCK[..registers.len()]);
        return;
    }

    for chunk in registers.chunks_mut(BLOCK.len()) {
        chunk.copy_from_slice(&BLOCK[..chunk.len()]);
    }
}

#[cfg(all(test, debug_assertions))]
mod register_poison_tests {
    #[test]
    #[allow(clippy::disallowed_methods, reason = "checks host stack words")]
    fn every_register_keeps_the_exact_debug_pattern_and_slice_boundaries() {
        for size in [0, 1, 7, 8, 31, 32, 33, 63, 64, 65, 127, 128, 129, 1024] {
            let mut guarded = vec![0x1234_5678_9abc_def0; size + 2];

            super::poison_registers(&mut guarded[1..=size]);
            assert_eq!(guarded[0], 0x1234_5678_9abc_def0);
            assert_eq!(guarded[size + 1], 0x1234_5678_9abc_def0);

            for word in &guarded[1..=size] {
                assert_eq!(word.to_ne_bytes(), 0xdead_beef_dead_beefu64.to_ne_bytes());
            }
        }
    }
}

/// The memory interpreted frames live on: the words of an allocation of its own, or of a mapping
/// somebody else owns (a fiber's, `fibers.rs`). It frees only what it allocated; its words are
/// read and written as program memory (`ProgramMemory`).
pub(super) struct ValueStack {
    /// The host address of the first word.
    words: HostAddr,
    len: usize,
    /// How many words the memory has room for: more than `len` where only the first `len` are
    /// committed yet ([`ValueStack::grow_to`]).
    reserved: usize,
    owner: Owner,
}

/// What a stack has to give back.
enum Owner {
    /// Somebody else's memory.
    Borrowed,
    /// A zeroed block, of the program's window or of the host, freed when the stack goes.
    Block(
        #[allow(dead_code, reason = "owning it is the point: dropping it frees it")]
        super::ZeroedBlock,
    ),
}

impl Default for ValueStack {
    fn default() -> Self {
        ValueStack {
            words: HostAddr(8),
            len: 0,
            reserved: 0,
            owner: Owner::Borrowed,
        }
    }
}

impl ValueStack {
    /// `len` zeroed words of host memory. Aborts like `Vec` when the host has none.
    pub(super) fn heap(len: usize) -> Self {
        let Ok(layout) = std::alloc::Layout::array::<u64>(len) else {
            panic!("an interpreter stack of {len} words is larger than memory");
        };
        let Some(block) = super::ZeroedBlock::new(layout.size(), 8) else {
            std::alloc::handle_alloc_error(layout);
        };

        ValueStack {
            words: HostAddr(block.addr()),
            len,
            reserved: len,
            owner: Owner::Block(block),
        }
    }

    /// `len` zeroed words inside `window`, so the program may point at them; host memory when
    /// there is no window. `None` when the memory cannot be had.
    pub(super) fn in_window(
        window: Option<&std::sync::Arc<super::Window>>,
        len: usize,
    ) -> Option<Self> {
        let Some(window) = window else {
            return Some(Self::heap(len));
        };
        let block = super::ZeroedBlock::in_window(Some(window), len * 8, 4096)?;

        Some(ValueStack {
            words: window.addresses().host(block.addr()),
            len,
            reserved: len,
            owner: Owner::Block(block),
        })
    }

    /// `committed` bytes of memory that outlives the stack and is zeroed, at the start of a
    /// reservation of `reserved` bytes: the rest is committed as frames reach it.
    #[cfg(all(
        any(unix, windows),
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
    pub(super) fn borrowed(
        words: HostAddr,
        committed: Committed,
        reserved: super::host_pages::Reserved,
    ) -> Self {
        ValueStack {
            words,
            len: committed.0 / 8,
            reserved: reserved.0 / 8,
            owner: Owner::Borrowed,
        }
    }
}

impl ValueStack {
    /// The host address of the first word.
    #[inline(always)]
    pub(super) fn addr(&self) -> HostAddr {
        self.words
    }

    /// How many words the stack has.
    #[inline(always)]
    pub(super) fn len(&self) -> usize {
        self.len
    }

    /// How many words the memory has room for. Unlike `len`, it never changes.
    #[inline(always)]
    pub(super) fn room(&self) -> usize {
        self.reserved
    }

    /// Commits words until the first `bytes` are usable, `step` bytes at a time. `false`
    /// when the reservation has no room for them or the system refuses.
    #[cold]
    pub(super) fn grow_to(&mut self, bytes: u64, step: Committed) -> bool {
        use super::host_pages::{self, Access};
        let Ok(wanted) = usize::try_from(bytes.div_ceil(8)) else {
            return false;
        };

        if wanted > self.reserved {
            return false;
        }

        let len = wanted.next_multiple_of(step.0 / 8).min(self.reserved);
        let from = self.words.0 as usize + self.len * 8;

        if !host_pages::commit(from, (len - self.len) * 8, Access::ReadWrite) {
            return false;
        }

        self.len = len;
        true
    }

    /// Whether the stack has no words: the placeholder `take_exec_state` leaves behind.
    #[inline(always)]
    pub(super) fn is_empty(&self) -> bool {
        self.len == 0
    }
}

impl ValueStack {
    /// Is this the empty stack `take_exec_state` leaves behind? It owns nothing, so it needs no drop.
    #[inline(always)]
    fn is_placeholder(&self) -> bool {
        self.len == 0 && matches!(self.owner, Owner::Borrowed)
    }
}

/// What a thread running interpreted code keeps of `Interp` while another thread has it, or
/// while it is inside a native call.
#[derive(Default)]
pub(super) struct ExecState {
    pub(super) stack: ValueStack,
    pub(super) sp: u64,
    pub(super) depth: usize,
    /// How far below `MAX_DEPTH` calls must stop for now: a fiber whose native stack is not all
    /// committed yet (Windows) may only go as deep as that part holds. Zero for everything else.
    pub(super) depth_deficit: usize,
    /// Address of the fiber's `Region` that `grow_native_stack` commits more of; zero without one.
    pub(super) native_growth: usize,
    pub(super) calls: Vec<Call>,
    pub(super) loc: Option<(u32, u32, u32)>,
    pub(super) trace_loc: Option<Option<(u32, u32, u32)>>,
}

impl Interp {
    /// Calls after which a procedure is built again for what only pays off in hot code.
    const HOT_CALLS: u32 = 400;

    /// The bytes of window a stack of `wanted` bytes takes: a 64 KiB window (2-byte pointers)
    /// has room for a 16 KiB stack beside the program's data, not a megabytes-deep one.
    pub(super) fn stack_bytes(&self, wanted: usize) -> usize {
        match self.window.as_ref().map(|w| w.pointer_size()) {
            Some(2) => wanted.min(4 << 10),
            _ => wanted,
        }
    }

    /// A fresh interpreter stack of `words` words, in the program's window when it has one.
    pub(super) fn new_stack(&mut self, words: usize) -> Res<ValueStack> {
        match ValueStack::in_window(self.window.as_ref(), words) {
            Some(stack) => Ok(stack),
            None => self.trap("cannot allocate the interpreter stack"),
        }
    }

    /// The frame of procedure `id`, made on its first call (and again when its body was
    /// replaced). The reference stays valid for as long as the interpreter lives: frames are
    /// boxed and a replaced one is kept in `retired`, since it may still be running.
    #[inline(always)]
    #[allow(unsafe_code, reason = "frames outlive the borrow of `self`; see above")]
    pub(super) fn frame<'f>(
        &mut self,
        program: &Program,
        id: FuncId,
        func: &ir::Func,
    ) -> &'f Frame {
        let i = id.0 as usize;

        if let Some(Some(f)) = self.frames.get(i)
            && f.code.source == code::fingerprint(func)
        {
            let calls = f.calls.get();

            if calls < Self::HOT_CALLS {
                f.calls.set(calls + 1);

                if calls + 1 == Self::HOT_CALLS {
                    // Built again when that changes anything: calls to build in, or a stack
                    // trace node nothing can read.
                    let quiet = f.node_size != 0 && self.quiet.is_quiet(&program.funcs, id.0);

                    if f.more || quiet {
                        return self.make_frame(program, id, func, Reach::All);
                    }
                }
            }

            let frame: *const Frame = &raw const **f;

            // SAFETY: see above.
            return unsafe { &*frame };
        }

        self.make_frame(program, id, func, Reach::Loops)
    }

    #[inline(never)]
    #[allow(unsafe_code, reason = "as for `frame`")]
    fn make_frame<'f>(
        &mut self,
        program: &Program,
        id: FuncId,
        func: &ir::Func,
        reach: Reach,
    ) -> &'f Frame {
        // The program may be between a failed foreign call and reading its error code.
        let _error = last_error::keep();
        let i = id.0 as usize;
        // Nothing is built in while something counts or follows each procedure's frames.
        let inlined = if self.profile.is_none() && self.lines.is_none() && !self.debugging() {
            let hooks = &self.hooks;

            inline_calls(
                program,
                &mut self.inline_bodies,
                id,
                func,
                reach,
                &|callee| hooks.get(callee.0 as usize).copied().flatten().is_some(),
            )
        } else {
            Inlined {
                func: None,
                more: false,
            }
        };
        // A procedure is built again once it is hot, for what only pays off then.
        let calls = if reach == Reach::Loops {
            0
        } else {
            u32::MAX
        };
        let more = inlined.more;
        let built = inlined.func.map(Box::new);
        let original = func;
        let func = built.as_deref().unwrap_or(func);
        let mut offsets = Vec::with_capacity(func.slots.len());
        let mut size = 0u64;
        let mut frame_align = 16u64;

        for slot in &func.slots {
            let align = slot.align.clamp(8, 4096);

            frame_align = frame_align.max(align);
            size = size.next_multiple_of(align);
            offsets.push(size);
            size += slot.size.max(1);
        }

        let native_procs = self.native_procs();
        // Straightened control flow skips some block entries, which `-profile` and `-coverage` count.
        let mut code = code::build(
            func,
            &offsets,
            native_procs,
            &|g| {
                program
                    .globals
                    .get(g.0 as usize)
                    .is_some_and(|g| g.read_only)
            },
            code::Form {
                straighten: (self.profile.is_none() || !profile::exact()) && self.lines.is_none(),
                debug: self.debugging(),
                fuse: self.profile.is_none() && self.lines.is_none() && !self.debugging(),
            },
            &self.layout,
            self.addresses,
        );

        // The frame is found again by the procedure's own IR.
        code.source = code::fingerprint(original);

        if self.debugging() {
            let mut lines: Vec<(u32, u32, u32, bool)> = code
                .ops
                .iter()
                .filter_map(|op| match *op {
                    code::Op::Line {
                        file,
                        line,
                        col,
                        first,
                    } => Some((file, line, col, first)),
                    _ => None,
                })
                .collect();

            lines.dedup();
            self.debug_built(program, &lines);
        }

        // A procedure nothing can read the trace from needs no node, as in compiled code; whether
        // that holds is worked out for the procedures that run a lot.
        let node_size = match &program.stack_trace {
            Some(layout)
                if func.trace.is_some()
                    && !(reach == Reach::All && self.quiet.is_quiet(&program.funcs, id.0)) =>
            {
                layout.node.size.next_multiple_of(8)
            }
            _ => 0,
        };
        let frame = Box::new(Frame {
            offsets,
            size: size.next_multiple_of(16),
            align: frame_align,
            node_size,
            code,
            widths: packed_widths(&original.sig).unwrap_or(0),
            built,
            calls: std::cell::Cell::new(calls),
            more,
            trace_info: std::cell::Cell::new(0),
        });

        if self.frames.len() <= i {
            self.frames.resize_with(i + 1, || None);
        }

        let ptr: *const Frame = &raw const *frame;

        if let Some(old) = self.frames[i].replace(frame) {
            self.retired.push(old);
        }

        // SAFETY: see `frame`.
        unsafe { &*ptr }
    }

    #[inline]
    pub(super) fn take_exec_state(&mut self) -> ExecState {
        ExecState {
            stack: std::mem::take(&mut self.stack),
            sp: self.sp,
            depth: self.depth,
            depth_deficit: self.depth_deficit,
            native_growth: self.native_growth,
            calls: std::mem::take(&mut self.calls),
            loc: self.loc,
            trace_loc: self.trace_loc,
        }
    }

    #[inline]
    pub(super) fn put_exec_state(&mut self, state: ExecState) {
        // What was left behind is almost always the placeholder, which owns nothing: skip the drop.
        let old = std::mem::replace(&mut self.stack, state.stack);

        if old.is_placeholder() {
            std::mem::forget(old);
        } else {
            drop(old);
        }

        self.sp = state.sp;
        self.depth = state.depth;
        self.depth_deficit = state.depth_deficit;
        self.native_growth = state.native_growth;
        self.calls = state.calls;
        self.loc = state.loc;
        self.trace_loc = state.trace_loc;
    }
}
