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

    /// Notes that a compile-time run ended in an error, so what it would have run after is
    /// unknown (see `ide_run_failed`).
    pub(crate) fn ide_note_run_failed(&mut self) {
        if let Some(facts) = self.ed.facts_mut() {
            facts.run_failed = true;
        }
    }

    /// Whether a compile-time run of this compile ended in an error. No edit of its bodies may
    /// be made in place: the edit may let the run go on, which a finished compile does not do.
    pub fn ide_run_failed(&self) -> bool {
        self.ed.facts().is_some_and(|facts| facts.run_failed)
    }

    /// Whether compile-time code of this compile could have executed the body of `id`.
    pub(crate) fn ide_ran_at_compile_time(&self, id: ProcId) -> bool {
        self.ed
            .facts()
            .is_some_and(|facts| facts.ran_procs.contains(&id))
    }

    /// Whether compile-time code may have been given a line or column of `file` at or after byte
    /// `from`: an edit that moves them leaves what that code made stale. A place counts when a
    /// procedure around it ran at compile time, or when none is around it (a top-level `#run`).
    pub fn ide_location_read_from(&self, file: crate::source::FileId, from: u32) -> bool {
        if self.ct.executions == 0 {
            return false;
        }

        self.ct
            .located
            .iter()
            .filter(|s| s.file == file && s.start >= from)
            .any(|s| {
                let mut around = self
                    .pr
                    .ids()
                    .filter(|&id| {
                        let p = self.proc(id).span;

                        p.file == file && p.start <= s.start && s.end <= p.end
                    })
                    .peekable();

                around.peek().is_none() || around.any(|id| self.ide_ran_at_compile_time(id))
            })
    }
}
