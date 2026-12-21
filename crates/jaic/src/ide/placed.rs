//! What calls made, kept true through edits. An error in an instance of a polymorphic procedure names
//! the call that made it, and an edit can replace the text of that call while the instance stays. A
//! macro nothing expands is sketched, and an edit can take its last expansion away or write its first.
use crate::diagnostics::Diagnostic;
use crate::fxhash::HashSet;
use crate::ide::Owner;
use crate::sema::Compiler;
use crate::sema::value::ProcId;
use crate::source::Span;

/// An instance that failed is used only by calls the edit did not check again, so where a fresh
/// check would first ask for it is not known.
pub(super) struct Unplaced;

impl Compiler {
    /// Forgets the place of the instances first asked for in the text at `within`, which an edit
    /// replaces. The next call that asks for one is its place (`Compiler::instantiate`).
    pub(super) fn ide_unplace_instances(&mut self, within: Span) {
        let mut moved = Vec::new();

        for id in self.pr.ids() {
            let p = self.proc(id);
            let at = p.instantiated_at;

            if p.bindings.is_some()
                && at.file == within.file
                && within.start <= at.start
                && at.end <= within.end
            {
                moved.push(id);
            }
        }

        for &id in &moved {
            self.pr.procs[id.0 as usize].instantiated_at = Span::NONE;
        }

        if let Some(facts) = self.ed.facts_mut() {
            facts.unplaced.extend(moved);
        }
    }

    /// Checks the instances that lost their place and had failed again, so that their errors name
    /// the calls the text has now. Returns the errors they make and those they had.
    pub(super) fn ide_place_instances(
        &mut self,
    ) -> Result<(Vec<Diagnostic>, Vec<Diagnostic>), Unplaced> {
        let (mut errors, mut taken_back) = (Vec::new(), Vec::new());
        let unplaced = self
            .ed
            .facts_mut()
            .map_or_else(Vec::new, |facts| std::mem::take(&mut facts.unplaced));

        // The last instance made is checked first, as the queue of a fresh check has it: where
        // several fail in one place, the first error is the one shown.
        for id in unplaced.into_iter().rev() {
            let had = self.ide_errors_of_body(id);

            if self.ide_gone(id) || had.is_empty() {
                continue;
            }

            if self.proc(id).instantiated_at == Span::NONE {
                return Err(Unplaced);
            }

            taken_back.extend(had);
            // The failure remembered names the call that went.
            self.ide_failure_changed(id);
            self.pr.lenient_failures.remove(&id);

            let _ = self.ide_recheck_body(id);

            if let Some(facts) = self.ed.facts_mut() {
                errors.extend(facts.errors.retract(Owner::Body(id)));
            }
        }

        Ok((errors, taken_back))
    }

    /// The macros the program expands now.
    pub(super) fn ide_expanded_macros(&self) -> HashSet<ProcId> {
        self.ed.facts().map_or_else(HashSet::default, |facts| {
            facts.expanded_macros.keys().copied().collect()
        })
    }

    /// After an edit of a program that expanded the macros `before`: a macro it no longer expands is
    /// sketched, and one it expands for the first time loses its sketch, as in a fresh check.
    /// Whether there was either.
    pub(super) fn ide_settle_macros(&mut self, before: &HashSet<ProcId>) -> bool {
        let now = self.ide_expanded_macros();
        let of = |id: &ProcId| self.proc(*id).generic.unwrap_or(*id);
        let gone: Vec<ProcId> = before.difference(&now).map(of).collect();
        let come: Vec<ProcId> = now.difference(before).map(of).collect();

        let changed = !(gone.is_empty() && come.is_empty());

        self.ide_forget_sketches(come);

        if !gone.is_empty()
            && self
                .ed
                .facts()
                .is_some_and(|facts| !facts.sketch_runs.is_empty())
        {
            self.ide_sketch_origins(&gone);
        }

        changed
    }

    /// The errors the last check of the body of `id` made, those already handed out included.
    fn ide_errors_of_body(&self, id: ProcId) -> Vec<Diagnostic> {
        let recorded = self
            .ed
            .facts()
            .into_iter()
            .flat_map(|facts| facts.errors.of(Owner::Body(id)).cloned());
        let returned = self
            .pr
            .lenient_failures
            .get(&id)
            .map(|(_, error)| (**error).clone());

        recorded.chain(returned).collect()
    }
}
