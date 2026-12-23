//! Defining a function body: parameters, value slots and block order.
use inkwell::basic_block::BasicBlock;
use inkwell::types::{BasicTypeEnum, IntType};
use inkwell::values::{BasicValueEnum, FunctionValue, IntValue, PointerValue};
use jaic::abi::Passing;
use jaic::ir::{Func, Linkage as IrLinkage, Term, Ty, Val};

use super::error::Error;
use super::plan::{ParamPlan, RetPlan};
use super::state::FnState;
use super::{Backend, R};
use crate::debuginfo::is_entry_shim;

impl<'ctx> Backend<'ctx, '_> {
    pub(super) fn define_function(&self, func: &Func, function: FunctionValue<'ctx>) -> R<()> {
        let alloca_block = self.ctx.append_basic_block(function, "allocas");
        let allocas = self.ctx.create_builder();

        allocas.position_at_end(alloca_block);

        // Reachable blocks in reverse post-order, so definitions precede uses.
        let order = reverse_post_order(func);
        let (joined, sole_pred) = joined_blocks(func, &order);
        let mut blocks = vec![None; func.blocks.len()];

        for &b in order.iter().filter(|&&b| !joined[b]) {
            blocks[b] = Some(self.ctx.append_basic_block(function, &format!("b{b}")));
        }

        let mut st = FnState {
            function,
            vals: vec![None; func.vals.len()],
            slots: Vec::new(),
            blocks,
            allocas,
            reg_ret: None,
            dbg: None,
            loc: (func.source_file, 0),
            checks: jaic::ir::NullChecks::new(func),
            flags: vec![None; func.vals.len()],
            target: self.function_target(func),
        };

        if let Some(debug) = &self.debug
            && !is_entry_shim(func)
        {
            let local = func.linkage == IrLinkage::Internal;

            st.dbg = Some(debug.begin_function(func, function, local, &self.builder, &st.allocas));
        }

        self.bind_params(&mut st, func, alloca_block)?;

        for slot in &func.slots {
            let p = self.entry_alloca(&st, slot.size, slot.align)?;

            st.slots.push(p);
        }

        if let (Some(debug), Some(dbg)) = (&self.debug, &mut st.dbg) {
            dbg.declare_vars(debug, func, &st.slots, &st.vals, &st.allocas, alloca_block);
        }

        let mut previous = None;

        for &first in order.iter().filter(|&&b| !joined[b]) {
            self.builder
                .position_at_end(st.blocks[first].expect("reachable block"));

            // A block that only the jump ending the one before it leads to is written on, in
            // the same LLVM block: the jump itself is not emitted.
            let mut b = first;

            loop {
                let block = &func.blocks[b];

                // What the null checks learned holds in a block that only the block lowered
                // just before it leads to, and a joined one is the same LLVM block.
                st.checks.enter_block(
                    jaic::ir::BlockId(b as u32),
                    sole_pred[b].is_some() && sole_pred[b] == previous,
                );

                if let (Some(debug), Some(dbg)) = (&self.debug, &mut st.dbg) {
                    dbg.enter_block(debug, func, &self.builder, b);
                }

                for inst in &block.insts {
                    self.inst(&mut st, func, inst)?;
                }

                let next = match &block.term {
                    Term::Jump(next) if joined[next.0 as usize] => Some(next.0 as usize),
                    _ => None,
                };

                if next.is_none() {
                    self.term(&st, func, &block.term)?;
                }

                if let Some(dbg) = &mut st.dbg {
                    dbg.leave_block(&block.term);
                }

                previous = Some(b);

                match next {
                    Some(next) => b = next,
                    None => break,
                }
            }
        }

        let entry = st.blocks[0].expect("entry block is reachable");

        if let Some(dbg) = &st.dbg {
            dbg.finish_entry(&st.allocas);
            self.builder.unset_current_debug_location();
        }

        st.allocas.build_unconditional_branch(entry)?;
        Ok(())
    }

    /// Bind the IR parameters to the LLVM ones. With the C ABI, by-value aggregates arrive
    /// in registers (stored to memory here), by `byval` pointer or as a caller copy; the IR
    /// sees a pointer to each. An aggregate result is written through the IR's last
    /// parameter: the `sret` pointer, or memory `Term::Ret` returns in registers.
    fn bind_params(&self, st: &mut FnState<'ctx>, func: &Func, entry: BasicBlock<'ctx>) -> R<()> {
        let lowered = self.lower_sig(&func.sig);
        let params: Vec<BasicValueEnum<'ctx>> = st.function.get_param_iter().collect();
        let mut k = 0;

        self.builder.position_at_end(entry);

        for (i, plan) in lowered.params.iter().enumerate() {
            if lowered.is_sret(k) {
                k += 1;
            }

            let value: BasicValueEnum<'ctx> = match plan {
                ParamPlan::Scalar(_) => {
                    k += 1;
                    params[k - 1]
                }
                ParamPlan::AggArray(layout, pieces) => {
                    let array = params[k].into_array_value();

                    k += 1;
                    let tmp = self.call_temp(st, layout.size, layout.align)?;

                    for (n, p) in pieces.iter().enumerate() {
                        let piece = self.builder.build_extract_value(array, n as u32, "")?;

                        self.builder
                            .build_store(self.gep_const(tmp, p.offset)?, piece)?;
                    }

                    tmp.into()
                }
                ParamPlan::AggQuad(layout) => {
                    let value = params[k];

                    k += 1;
                    let tmp = self.call_temp(st, layout.size, layout.align)?;

                    self.builder.build_store(tmp, value)?;
                    tmp.into()
                }
                ParamPlan::Agg(layout, passing) => match passing {
                    Passing::ByVal | Passing::Indirect => {
                        k += 1;
                        params[k - 1]
                    }
                    Passing::Registers(pieces) => {
                        let tmp = self.call_temp(st, layout.size, layout.align)?;

                        for p in pieces {
                            self.builder
                                .build_store(self.gep_const(tmp, p.offset)?, params[k])?;
                            k += 1;
                        }

                        tmp.into()
                    }
                },
                ParamPlan::Dropped => match &lowered.ret {
                    RetPlan::Sret => params[lowered.sret_at as usize],
                    RetPlan::Registers(layout, pieces) => {
                        let tmp = self.call_temp(st, layout.size, layout.align)?;

                        st.reg_ret = Some((pieces.clone(), tmp));
                        tmp.into()
                    }
                    RetPlan::Scalars(_) => {
                        return Err("aggregate out-pointer without a C return".into());
                    }
                },
            };

            st.vals[i] = Some(value);
        }

        Ok(())
    }

    pub(super) fn entry_alloca(
        &self,
        st: &FnState<'ctx>,
        size: u64,
        align: u64,
    ) -> R<PointerValue<'ctx>> {
        let ptr = st
            .allocas
            .build_alloca(self.bytes_ty(size.max(1)), "slot")?;
        // A narrow target's ABI aligns 64-bit integers to 4 inside aggregates, but a 64-bit atomic
        // needs 8, and a slot may always be aligned more than its type asks: scalars of 8 bytes
        // or more take the preferred alignment (`i64:32:64` in LLVM's i686 layout).
        let align = if self.layout.is_narrow() && size >= 8 {
            align.max(8)
        } else {
            align
        };

        if let Some(inst) = ptr.as_instruction() {
            inst.set_alignment(align.clamp(1, 1 << 16).next_power_of_two() as u32)
                .map_err(|e| Error(e.to_string()))?;
        }

        Ok(ptr)
    }

    pub(super) fn get(&self, st: &FnState<'ctx>, v: Val) -> R<BasicValueEnum<'ctx>> {
        if let Some(value) = st.vals[v.0 as usize] {
            return Ok(value);
        }

        // A comparison's byte is widened where it is used, if it is: a branch on it uses the
        // `i1` and leaves the compare with one user, which is what lets instruction selection
        // fuse the compare into the branch.
        match st.flags[v.0 as usize] {
            Some(flag) => Ok(self
                .builder
                .build_int_z_extend(flag, self.ctx.i8_type(), "")?
                .into()),
            None => Err(Error(format!("use of undefined value %{}", v.0))),
        }
    }

    pub(super) fn set(&self, st: &mut FnState<'ctx>, v: Val, value: BasicValueEnum<'ctx>) {
        st.vals[v.0 as usize] = Some(value);

        // A variable whose address is computed here: copy it where its debug info looks.
        if let Some(slot) = st.dbg.as_ref().and_then(|d| d.watched(v)) {
            let _ = self.builder.build_store(slot, value);
        }
    }

    pub(super) fn get_int(&self, st: &FnState<'ctx>, v: Val) -> R<IntValue<'ctx>> {
        self.as_int(self.get(st, v)?)
    }

    pub(super) fn get_ptr(&self, st: &FnState<'ctx>, v: Val) -> R<PointerValue<'ctx>> {
        let value = self.get(st, v)?;
        self.coerce(value, Ty::Ptr).map(|p| p.into_pointer_value())
    }

    /// View any scalar as an integer (pointers via `ptrtoint`).
    pub(super) fn as_int(&self, v: BasicValueEnum<'ctx>) -> R<IntValue<'ctx>> {
        match v {
            BasicValueEnum::IntValue(i) => Ok(i),
            BasicValueEnum::PointerValue(p) => {
                Ok(self.builder.build_ptr_to_int(p, self.ctx.i64_type(), "")?)
            }
            other => Err(Error(format!("expected an integer, found {other:?}"))),
        }
    }

    /// Adjust `v` to the LLVM type of `ty` where the IR is loose about
    /// pointer/integer identity.
    /// The integer type an atomic access of an IR `ty` goes through: LLVM's atomic operations
    /// compare and exchange bits, so floats and pointers use the integer of their width.
    pub(super) fn atomic_int_ty(&self, ty: Ty) -> R<IntType<'ctx>> {
        Ok(match ty {
            Ty::I8 => self.ctx.i8_type(),
            Ty::I16 => self.ctx.i16_type(),
            Ty::I32 | Ty::F32 => self.ctx.i32_type(),
            Ty::I64 | Ty::F64 => self.ctx.i64_type(),
            Ty::Ptr => self.word_ty(),
            _ => return Err("an atomic operation takes 1, 2, 4 or 8 bytes".into()),
        })
    }

    /// `v` as the integer of its width (see `atomic_int_ty`).
    pub(super) fn atomic_bits(&self, v: BasicValueEnum<'ctx>) -> R<IntValue<'ctx>> {
        match v {
            BasicValueEnum::FloatValue(f) => {
                let int = match f.get_type().get_bit_width() {
                    16 => self.ctx.i16_type(),
                    32 => self.ctx.i32_type(),
                    64 => self.ctx.i64_type(),
                    _ => return Err("an atomic operation takes 1, 2, 4 or 8 bytes".into()),
                };
                Ok(self.builder.build_bit_cast(f, int, "")?.into_int_value())
            }
            // A pointer is atomic at its own width.
            BasicValueEnum::PointerValue(p) => {
                Ok(self.builder.build_ptr_to_int(p, self.word_ty(), "")?)
            }
            other => self.as_int(other),
        }
    }

    pub(super) fn coerce(&self, v: BasicValueEnum<'ctx>, ty: Ty) -> R<BasicValueEnum<'ctx>> {
        let want = self.ll(ty);

        if v.get_type() == want {
            return Ok(v);
        }

        Ok(match (v, want) {
            (BasicValueEnum::PointerValue(p), BasicTypeEnum::IntType(t)) => {
                self.builder.build_ptr_to_int(p, t, "")?.into()
            }
            (BasicValueEnum::IntValue(i), BasicTypeEnum::PointerType(t)) => {
                let i = self
                    .builder
                    .build_int_z_extend_or_bit_cast(i, self.ctx.i64_type(), "")?;
                self.builder.build_int_to_ptr(i, t, "")?.into()
            }
            (BasicValueEnum::IntValue(i), BasicTypeEnum::IntType(t)) => self
                .builder
                .build_int_z_extend_or_bit_cast(i, t, "")?
                .into(),
            (v, want) => self
                .builder
                .build_bit_cast(v, want, "")
                .map_err(|_| Error(format!("cannot convert {v:?} to {want:?}")))?,
        })
    }

    pub(super) fn gep(
        &self,
        base: PointerValue<'ctx>,
        offset: IntValue<'ctx>,
    ) -> R<PointerValue<'ctx>> {
        let p = crate::llvm_c::byte_gep(&self.builder, self.ctx, base, offset)?;
        Ok(p)
    }

    pub(super) fn gep_const(&self, base: PointerValue<'ctx>, offset: u64) -> R<PointerValue<'ctx>> {
        if offset == 0 {
            return Ok(base);
        }

        self.gep(base, self.ctx.i64_type().const_int(offset, false))
    }

    pub(super) fn i64_of(&self, v: IntValue<'ctx>) -> R<IntValue<'ctx>> {
        Ok(self
            .builder
            .build_int_z_extend_or_bit_cast(v, self.ctx.i64_type(), "")?)
    }
}

/// The blocks of `func` that follow their only predecessor, which ends in a jump to them, and
/// the only predecessor of every block that has one. A joined block is emitted in that
/// predecessor's LLVM block, so a straight line of IR blocks is one block for LLVM, as it would
/// be after its first CFG simplification.
fn joined_blocks(func: &Func, order: &[usize]) -> (Vec<bool>, Vec<Option<usize>>) {
    let mut entries = vec![0u32; func.blocks.len()];

    // The function's own entry counts as a way in.
    entries[0] = 1;

    for &b in order {
        match &func.blocks[b].term {
            Term::Jump(t) => entries[t.0 as usize] += 1,
            Term::Branch {
                then_block,
                else_block,
                ..
            } => {
                entries[then_block.0 as usize] += 1;
                entries[else_block.0 as usize] += 1;
            }
            Term::Switch {
                cases,
                default,
                ..
            } => {
                for (_, t) in cases {
                    entries[t.0 as usize] += 1;
                }

                entries[default.0 as usize] += 1;
            }
            _ => {}
        }
    }

    let mut joined = vec![false; func.blocks.len()];

    for &b in order {
        if let Term::Jump(t) = &func.blocks[b].term
            && t.0 as usize != b
            && entries[t.0 as usize] == 1
        {
            joined[t.0 as usize] = true;
        }
    }

    // The block that is the only way into each block with one.
    let mut sole_pred = vec![None; func.blocks.len()];

    for &b in order {
        let mut note = |t: usize| {
            if entries[t] == 1 && t != 0 {
                sole_pred[t] = Some(b);
            }
        };

        match &func.blocks[b].term {
            Term::Jump(t) => note(t.0 as usize),
            Term::Branch {
                then_block,
                else_block,
                ..
            } => {
                note(then_block.0 as usize);
                note(else_block.0 as usize);
            }
            Term::Switch {
                cases,
                default,
                ..
            } => {
                for (_, t) in cases {
                    note(t.0 as usize);
                }

                note(default.0 as usize);
            }
            _ => {}
        }
    }

    (joined, sole_pred)
}

/// Reachable blocks of `func` in reverse post-order, entry first.
fn reverse_post_order(func: &Func) -> Vec<usize> {
    fn succs(term: &Term) -> Vec<usize> {
        match term {
            Term::Jump(t) => vec![t.0 as usize],
            Term::Branch {
                then_block,
                else_block,
                ..
            } => vec![then_block.0 as usize, else_block.0 as usize],
            Term::Switch {
                cases,
                default,
                ..
            } => cases
                .iter()
                .map(|(_, t)| t.0 as usize)
                .chain([default.0 as usize])
                .collect(),
            Term::Ret(_) | Term::Unreachable => Vec::new(),
        }
    }

    let mut visited = vec![false; func.blocks.len()];
    let mut post = Vec::new();
    // Iterative DFS: (block, successors visited so far). Successors are taken last to first, so
    // that in the reversed order the first one (a branch's `then`, a loop's body) follows its
    // block and unoptimised code (no block placement) falls through into it.
    let mut stack = vec![(0usize, 0usize)];

    visited[0] = true;

    while let Some(&mut (block, ref mut next)) = stack.last_mut() {
        let s = succs(&func.blocks[block].term);

        if *next < s.len() {
            let t = s[s.len() - 1 - *next];

            *next += 1;

            if !visited[t] {
                visited[t] = true;
                stack.push((t, 0));
            }
        } else {
            post.push(block);
            stack.pop();
        }
    }

    post.reverse();
    post
}
