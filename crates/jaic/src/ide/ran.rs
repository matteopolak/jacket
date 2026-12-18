//! Which bodies compile-time code ran, so an edit of one is checked as a whole program again.
use crate::ir::{self, FuncId};
use crate::sema::Compiler;
use crate::sema::value::ProcId;

impl Compiler {
    /// Notes what the compile-time run of the function `entry` could have executed: the
    /// functions it names directly, and those named by the procedure values in the data it
    /// reaches. Called while the lowered code is still there (`release_lowered_code`).
    pub(crate) fn ide_note_run_reach(&mut self, entry: FuncId) {
        if !self.ed.is_live() {
            return;
        }

        let mut funcs = vec![entry];
        let mut globals: Vec<ir::GlobalId> = Vec::new();
        let mut seen_globals = crate::fxhash::HashSet::default();
        let mut reached = Vec::new();

        loop {
            if let Some(f) = funcs.pop() {
                let Some(facts) = self.ed.facts_mut() else {
                    return;
                };

                if !facts.ran_funcs.insert(f) {
                    continue;
                }

                reached.push(f);

                let Some(slot) = self.out.program.funcs.get_mut(f.0 as usize) else {
                    continue;
                };
                let Some(mut func) = slot.take() else {
                    continue;
                };

                func.visit_refs(|r| {
                    match r {
                        ir::Ref::Func(x) => funcs.push(*x),
                        ir::Ref::Global(g) => globals.push(*g),
                        ir::Ref::Foreign(_) | ir::Ref::File(_) => {}
                    }

                    true
                });
                self.out.program.funcs[f.0 as usize] = Some(func);
            } else if let Some(g) = globals.pop() {
                if !seen_globals.insert(g) {
                    continue;
                }

                if let Some(global) = self.out.program.globals.get(g.0 as usize) {
                    for reloc in &global.relocs {
                        match reloc.target {
                            ir::RelocTarget::Func(x) => funcs.push(x),
                            ir::RelocTarget::Global(x) => globals.push(x),
                            ir::RelocTarget::Foreign(_) => {}
                        }
                    }
                }
            } else {
                break;
            }
        }

        let procs: Vec<ProcId> = reached
            .iter()
            .filter_map(|f| self.pr.func_procs.get(f).copied())
            .collect();

        if let Some(facts) = self.ed.facts_mut() {
            facts.ran_procs.extend(procs);
        }
    }

    /// Whether compile-time code of this compile could have executed the body of `id`.
    pub(super) fn ide_ran_at_compile_time(&self, id: ProcId) -> bool {
        self.ed
            .facts()
            .is_some_and(|facts| facts.ran_procs.contains(&id))
    }
}
