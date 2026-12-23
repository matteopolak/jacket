//! Calls of procedures declared `inline` (`Func::inline`) become the procedure's body, for a
//! backend that does not inline by itself (`Capabilities::inline_calls`). Only a procedure of one
//! block is taken: its instructions replace the call, with nothing else of the caller moved.
//!
//! The pass runs after stack traces are instrumented, so the body brings no record of its lines
//! into the caller's node, and keeps its `Loc`s: a failed check names the callee's file and line.

use super::{Callee, Func, InlineHint, Inst, Intrinsic, Program, RelocTarget, SlotId, Term, Val};
use super::{inst_vals_mut, term_uses_mut};
use crate::fxhash::HashMap;

/// Puts the body of each eligible procedure at its direct calls, callees first, so a chain of
/// `inline` procedures ends up in the outermost caller. `may` says which functions may be taken at
/// all (with debug information, the library's).
pub(crate) fn inline_calls(program: &mut Program, may: impl Fn(&Func) -> bool) {
    // What could stand at a call, and what does at one that says nothing.
    let taken: Vec<Taken> = program
        .funcs
        .iter()
        .map(|f| match f {
            Some(f) if eligible(f) && may(f) => {
                if f.inline == InlineHint::Always {
                    Taken::Always
                } else {
                    Taken::Asked
                }
            }
            _ => Taken::No,
        })
        .collect();

    if taken.iter().all(|&t| t == Taken::No) {
        return;
    }

    // One scan of the program answers what calls what; only a changed caller is read again.
    let mut names = Names::default();

    for func in &program.funcs {
        let range = names.scan(func.as_ref(), &taken);

        names.of.push(range);
    }

    let inlined = expand_all(&mut program.funcs, &taken, &mut names);

    drop_unnamed(program, &names, &inlined);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Taken {
    No,
    /// Where the call says `inline`.
    Asked,
    /// Declared `inline`: unless the call says `no_inline`.
    Always,
}

/// The function whose body is to stand at `inst`.
fn wanted(inst: &Inst, taken: &[Taken]) -> Option<usize> {
    let Inst::Call(call) = inst else {
        return None;
    };
    let Callee::Func(callee) = call.callee else {
        return None;
    };
    let callee = callee.0 as usize;
    let body = *taken.get(callee)?;
    let wanted = match call.hint {
        InlineHint::Never => false,
        InlineHint::Always => body != Taken::No,
        InlineHint::Default => body == Taken::Always,
    };

    wanted.then_some(callee)
}

/// The functions each function names, and whether each name is a call a body is to stand at.
#[derive(Default)]
struct Names {
    /// All functions' names, one after another.
    list: Vec<(u32, bool)>,
    /// Where each function's names are in `list`.
    of: Vec<std::ops::Range<usize>>,
}

impl Names {
    fn scan(&mut self, func: Option<&Func>, taken: &[Taken]) -> std::ops::Range<usize> {
        let start = self.list.len();

        for block in func.iter().flat_map(|f| &f.blocks) {
            for inst in &block.insts {
                match inst {
                    Inst::Call(call) => {
                        if let Callee::Func(id) = call.callee {
                            self.list.push((id.0, wanted(inst, taken).is_some()));
                        }
                    }
                    Inst::FuncAddr {
                        func, ..
                    } => self.list.push((func.0, false)),
                    _ => {}
                }
            }
        }

        start..self.list.len()
    }
}

/// Expands every function, callees first; answers which were put at a call.
fn expand_all(funcs: &mut [Option<Func>], taken: &[Taken], names: &mut Names) -> Vec<bool> {
    let mut inlined = vec![false; funcs.len()];
    let mut done = vec![false; funcs.len()];
    let mut open = vec![false; funcs.len()];
    // Depth first without recursion: a function is expanded when what it takes has been.
    let mut stack = Vec::new();

    for root in 0..funcs.len() {
        stack.push(root);

        while let Some(&at) = stack.last() {
            if done[at] {
                stack.pop();
                continue;
            }

            let waiting = stack.len();
            let mut calls = false;

            open[at] = true;

            for &(callee, wanted) in &names.list[names.of[at].clone()] {
                let callee = callee as usize;

                if wanted && callee != at {
                    calls = true;

                    if !done[callee] && !open[callee] {
                        stack.push(callee);
                    }
                }
            }

            if stack.len() > waiting {
                continue;
            }

            stack.pop();
            open[at] = false;
            done[at] = true;

            if calls && let Some(mut func) = funcs[at].take() {
                expand(&mut func, at, funcs, taken, &mut inlined);
                names.of[at] = names.scan(Some(&func), taken);
                funcs[at] = Some(func);
            }
        }
    }

    inlined
}

/// Removes the procedures of `inlined` that nothing names any more, so no code is written for a
/// body that only stands at its callers.
fn drop_unnamed(program: &mut Program, names: &Names, inlined: &[bool]) {
    // Module-level assembly may name any of them.
    if !program.module_asm.is_empty() || !inlined.contains(&true) {
        return;
    }

    let mut kept: Vec<bool> = inlined.iter().map(|&t| !t).collect();
    let mut work: Vec<usize> = (0..kept.len()).filter(|&i| kept[i]).collect();
    let in_data = program
        .globals
        .iter()
        .flat_map(|g| &g.relocs)
        .filter_map(|r| match r.target {
            RelocTarget::Func(f) => Some(f),
            _ => None,
        })
        .chain(program.check_failed);

    for id in in_data {
        let id = id.0 as usize;

        if !kept[id] {
            kept[id] = true;
            work.push(id);
        }
    }

    while let Some(at) = work.pop() {
        for &(named, _) in &names.list[names.of[at].clone()] {
            let named = named as usize;

            if !kept[named] {
                kept[named] = true;
                work.push(named);
            }
        }
    }

    for (func, kept) in program.funcs.iter_mut().zip(kept) {
        if !kept {
            *func = None;
        }
    }
}

/// Whether `func` may stand where it is called.
fn eligible(func: &Func) -> bool {
    func.sig.conv == super::Conv::Jai
        && func.sig.c_abi.is_none()
        && !func.sig.c_varargs
        && func.linkage == super::Linkage::Internal
        && func.target_features.is_none()
        && func.section.is_none()
        && !func.cold
        && func.trace.is_none()
        && func.blocks.len() == 1
        && matches!(func.blocks[0].term, Term::Ret(_))
        // Asks about its own frame.
        && !func.blocks[0].insts.iter().any(
            |i| matches!(i, Inst::Intrinsic(c) if c.op == Intrinsic::ReturnAddress),
        )
}

/// Whether an instruction may be null-checked, which follows the function it is in.
fn accesses_memory(inst: &Inst) -> bool {
    matches!(
        inst,
        Inst::Load { .. }
            | Inst::Store { .. }
            | Inst::Copy { .. }
            | Inst::Zero { .. }
            | Inst::Vector { .. }
            | Inst::Intrinsic(_)
    )
}

fn expand(
    caller: &mut Func,
    id: usize,
    funcs: &[Option<Func>],
    taken: &[Taken],
    inlined: &mut [bool],
) {
    let wanted = |inst: &Inst| wanted(inst, taken).filter(|&callee| callee != id);
    // Results of calls that stand for a value the caller had already.
    let mut now: HashMap<Val, Val> = HashMap::default();

    for block in 0..caller.blocks.len() {
        if !caller.blocks[block]
            .insts
            .iter()
            .any(|i| wanted(i).is_some())
        {
            continue;
        }

        // The last `Loc` before the block, in block order, which is the order code is written
        // in.
        let mut line = caller.blocks[..block]
            .iter()
            .rev()
            .find_map(|b| b.insts.iter().rev().find(|i| matches!(i, Inst::Loc { .. })))
            .cloned();
        let old = std::mem::take(&mut caller.blocks[block].insts);
        let mut insts = Vec::with_capacity(old.len());

        for inst in old {
            if matches!(inst, Inst::Loc { .. }) {
                line = Some(inst.clone());
            }

            let at = wanted(&inst);
            let body = at
                .and_then(|callee| funcs[callee].as_ref())
                // The callee's own checks stay as they are: a body whose accesses are checked
                // otherwise than the caller's cannot move into it.
                .filter(|callee| {
                    callee.null_checks == caller.null_checks
                        || !callee.blocks[0].insts.iter().any(accesses_memory)
                });
            let (Some(callee), Inst::Call(call)) = (body, &inst) else {
                insts.push(inst);
                continue;
            };
            let Term::Ret(returned) = &callee.blocks[0].term else {
                insts.push(inst);
                continue;
            };

            if call.args.len() != callee.sig.params.len() || call.results.len() != returned.len() {
                insts.push(inst);
                continue;
            }

            if let Some(at) = at {
                inlined[at] = true;
            }

            let params = call.args.len();
            // A value the body returns takes the number of the call's result, so nothing that
            // reads the result has to change.
            let mut vals = vec![None; callee.vals.len()];

            for (param, &arg) in vals.iter_mut().zip(&call.args) {
                *param = Some(arg);
            }

            for (&result, value) in call.results.iter().zip(returned) {
                match &mut vals[value.0 as usize] {
                    // Returned twice, or a parameter: the result stands for that value.
                    Some(known) => {
                        now.insert(result, *known);
                    }
                    empty => *empty = Some(result),
                }
            }

            let vals: Vec<Val> = vals
                .into_iter()
                .zip(&callee.vals)
                .map(|(val, &ty)| {
                    val.unwrap_or_else(|| {
                        let val = Val(u32::try_from(caller.vals.len()).unwrap_or(u32::MAX));

                        caller.vals.push(ty);
                        val
                    })
                })
                .collect();

            let slots = u32::try_from(caller.slots.len()).unwrap_or(u32::MAX);

            caller.slots.extend_from_slice(&callee.slots);

            let scope = match line {
                Some(Inst::Loc {
                    scope, ..
                }) => scope,
                _ => 0,
            };
            let mut moved_line = false;

            for inst in &callee.blocks[0].insts {
                let mut inst = inst.clone();

                inst_vals_mut(&mut inst, &mut |v| *v = vals[v.0 as usize]);

                match &mut inst {
                    Inst::SlotAddr {
                        slot, ..
                    } => *slot = SlotId(slot.0 + slots),
                    Inst::Loc {
                        scope: at, ..
                    } => {
                        // The callee's lexical scopes mean nothing here.
                        *at = scope;
                        moved_line = true;
                    }
                    _ => {}
                }

                insts.push(inst);
            }

            // Parameters are left out: a caller's value is not known to be an address because
            // the callee was given it as one.
            caller.trusted.extend(
                callee
                    .trusted
                    .iter()
                    .filter(|v| v.0 as usize >= params)
                    .map(|v| vals[v.0 as usize]),
            );

            if moved_line && let Some(line) = &line {
                insts.push(line.clone());
            }
        }

        caller.blocks[block].insts = insts;
    }

    if now.is_empty() {
        return;
    }

    let mut rename = |v: &mut Val| {
        while let Some(&next) = now.get(v) {
            *v = next;
        }
    };

    for block in &mut caller.blocks {
        for inst in &mut block.insts {
            inst_vals_mut(inst, &mut rename);
        }

        term_uses_mut(&mut block.term, &mut rename);
    }

    caller.trusted.iter_mut().for_each(&mut rename);

    if let Some(debug) = &mut caller.debug {
        debug.vars.iter_mut().for_each(|var| rename(&mut var.addr));
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Builder, Callee, Conv, InlineHint, Inst, Program, Sig, Ty};
    use super::inline_calls;

    fn sig() -> Sig {
        Sig {
            params: vec![Ty::Ptr],
            returns: vec![Ty::I64],
            conv: Conv::Jai,
            c_varargs: false,
            c_fixed: 0,
            c_abi: None,
        }
    }

    /// `read :: inline (p) -> p.*`, and `through` calling it, each with its own null checks.
    fn chain(callee_checks: bool, caller_checks: bool) -> Program {
        let mut callee = Builder::new("read".into(), sig());
        let p = callee.param(0);
        let value = callee.load(Ty::I64, p);

        callee.ret(vec![value]);

        let mut callee = callee.finish();

        callee.inline = InlineHint::Always;
        callee.null_checks = callee_checks;

        let mut caller = Builder::new("through".into(), sig());
        let p = caller.param(0);
        let result = caller.call(Callee::Func(super::super::FuncId(0)), vec![p], &[Ty::I64]);

        caller.ret(vec![result.get(0)]);

        let mut caller = caller.finish();

        caller.null_checks = caller_checks;
        Program {
            funcs: vec![Some(callee), Some(caller)],
            ..Program::default()
        }
    }

    fn calls(program: &Program) -> usize {
        program.funcs[1]
            .as_ref()
            .unwrap()
            .blocks
            .iter()
            .flat_map(|b| &b.insts)
            .filter(|i| matches!(i, Inst::Call(_)))
            .count()
    }

    #[test]
    fn a_body_moves_only_between_functions_that_check_alike() {
        for (callee, caller) in [(true, true), (false, false), (false, true), (true, false)] {
            let mut program = chain(callee, caller);
            let kept = callee != caller;

            inline_calls(&mut program, |_| true);
            assert_eq!(
                calls(&program),
                usize::from(kept),
                "callee {callee}, caller {caller}"
            );
            // The body goes when nothing calls it.
            assert_eq!(program.funcs[0].is_some(), kept);
        }
    }

    #[test]
    fn what_the_call_says_is_over_what_the_procedure_says() {
        for (declared, site, stays) in [
            (InlineHint::Always, InlineHint::Never, true),
            (InlineHint::Default, InlineHint::Default, true),
            (InlineHint::Default, InlineHint::Always, false),
            (InlineHint::Never, InlineHint::Always, false),
        ] {
            let mut program = chain(true, true);

            program.funcs[0].as_mut().unwrap().inline = declared;

            for inst in &mut program.funcs[1].as_mut().unwrap().blocks[0].insts {
                if let Inst::Call(call) = inst {
                    call.hint = site;
                }
            }

            inline_calls(&mut program, |_| true);
            assert_eq!(
                calls(&program),
                usize::from(stays),
                "{declared:?}, {site:?}"
            );
        }
    }

    #[test]
    fn a_procedure_the_caller_may_not_take_is_called() {
        let mut program = chain(true, true);

        inline_calls(&mut program, |_| false);
        assert_eq!(calls(&program), 1);
    }
}
