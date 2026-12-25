//! `break`, `continue` and `remove`: the loop each one is for, and what it does to it.
use crate::diagnostics::Code;
use crate::ir::{self, Ty};
use crate::sema::lower::{FnCtx, LoopRemove};
use crate::sema::{Compiler, Diagnostic, Result, Span, Sym, err};

impl Compiler {
    pub(super) fn check_break(
        &mut self,
        f: &mut FnCtx,
        label: Option<Sym>,
        is_break: bool,
        span: Span,
    ) -> Result<()> {
        let frame = match label {
            Some(l) => f.loops.iter().rev().find(|lp| lp.label == Some(l)).cloned(),
            None => f.loops.last().cloned(),
        };
        let Some(frame) = frame else {
            let what = if is_break {
                "break"
            } else {
                "continue"
            };

            return match label {
                Some(l) => no_loop_named(
                    f,
                    Diagnostic::new(
                        Code::NoEnclosingLoop,
                        span,
                        format!("{what}: no enclosing loop named `{l}`"),
                    ),
                ),
                None => err(Code::OutsideLoop, span, format!("{what} outside of a loop")),
            };
        };

        self.emit_defers(f, frame.defer_depth.position(), span)?;
        f.b.jump(if is_break {
            frame.break_block
        } else {
            frame.continue_block
        });
        Ok(())
    }

    pub(super) fn check_remove(
        &mut self,
        f: &mut FnCtx,
        label: Option<Sym>,
        span: Span,
    ) -> Result<()> {
        let frame = match label {
            Some(l) => f.loops.iter().rev().find(|lp| lp.label == Some(l)).cloned(),
            None => f.loops.last().cloned(),
        };
        let Some(frame) = frame else {
            return match label {
                Some(l) => no_loop_named(
                    f,
                    Diagnostic::new(
                        Code::RemoveNoEnclosing,
                        span,
                        format!("remove: no enclosing loop named `{l}`"),
                    ),
                ),
                None => err(
                    Code::RemoveOutsideLoop,
                    span,
                    "remove outside of a for loop",
                ),
            };
        };
        let (addr, index_slot, elem, reverse, kind, removed) = match frame.remove {
            LoopRemove::Array(addr, index_slot, elem, reverse, kind, removed) => {
                (addr, index_slot, elem, reverse, kind, removed)
            }
            LoopRemove::Unsupported(message) => return err(Code::RemoveUnsupported, span, message),
        };

        // array[it_index] = array[count-1]; count -= 1; it_index -= 1 (going forward: the
        // moved element is visited next; a reverse loop has already seen it). Once per
        // iteration: `it` is gone after the first, so a second `remove it` has nothing to do.
        if !f.removes.contains(&removed) {
            f.removes.push(removed);
        }

        let done = f.b.load(Ty::I8, removed);
        let zero = f.b.iconst(Ty::I8, 0);
        let first = f.b.cmp(ir::CmpOp::Eq, Ty::I8, done, zero);
        let remove_block = f.b.new_block();
        let after = f.b.new_block();

        f.b.branch(first, remove_block, after);
        f.b.switch_to(remove_block);
        let one8 = f.b.iconst(Ty::I8, 1);

        f.b.store(Ty::I8, removed, one8);
        let count = f.b.load(Ty::I64, addr);
        let dp = self.array_data_at(f, addr, kind);
        let data = f.b.load(Ty::Ptr, dp);
        let size = self.size_of(elem, span)?;
        let s = f.b.iconst(Ty::I64, size);
        let one = f.b.iconst(Ty::I64, 1);
        let last = f.b.bin(ir::BinOp::Sub, Ty::I64, count, one);
        let idx = f.b.load(Ty::I64, index_slot);
        let off_i = f.b.bin(ir::BinOp::Mul, Ty::I64, idx, s);
        let off_l = f.b.bin(ir::BinOp::Mul, Ty::I64, last, s);
        let dst = f.b.ptr_add(data, off_i);
        let src = f.b.ptr_add(data, off_l);

        f.b.copy(dst, src, size);
        f.b.store(Ty::I64, addr, last);

        if !reverse {
            let idx2 = f.b.bin(ir::BinOp::Sub, Ty::I64, idx, one);

            f.b.store(Ty::I64, index_slot, idx2);
        }

        f.b.jump(after);
        f.b.switch_to(after);
        Ok(())
    }
}

/// A label that names no loop is most often the loop's index, so say what does name one.
fn no_loop_named(f: &FnCtx, error: Diagnostic) -> Result<()> {
    Err(Box::new(match f.loops.last().and_then(|lp| lp.label) {
        Some(name) => error.with_help(format!(
            "a loop is named by its value, not its index: the innermost one here is `{name}`"
        )),
        None => error,
    }))
}
