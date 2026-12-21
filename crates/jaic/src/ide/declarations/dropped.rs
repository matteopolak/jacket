//! The polymorphic instances nothing uses any more: those that only the procedures an edit took
//! away (or checked again) used. A fresh check of the text would not have made them.
use crate::diagnostics::Diagnostic;
use crate::ide::Owner;
use crate::sema::Compiler;
use crate::sema::procs::BodyState;
use crate::sema::value::ProcId;
use crate::source::Span;

impl Compiler {
    /// Takes back the procedures written inside `within` (the lambdas of a body that is checked
    /// again or replaced): the compile keeps them in its tables, so their facts and the uses
    /// they held are left for the next `ide_drop_unused`.
    pub(in crate::ide) fn ide_forget_lambdas(&mut self, within: Span) {
        let (mut errors, mut used) = (Vec::new(), Vec::new());

        self.ide_forget_procs_within(within, &mut errors, &mut used);

        if let Some(facts) = self.ed.facts_mut() {
            facts.forgotten_errors.append(&mut errors);
            facts.forgotten_uses.append(&mut used);
        }
    }

    /// Takes back the instances among `used` that nothing uses now, and those only they used:
    /// their facts and errors go, and a procedure left with no instance is sketched, as a fresh
    /// check leaves one nothing calls. Returns the errors they had.
    ///
    /// `used` is what the bodies an edit took away or checked again used, found before the edit.
    /// `None` when a library body that is checked only for those that use it (see
    /// `ide_on_demand`) is left with no use: a fresh check would not check it, and what the
    /// checks of the library bodies the lints ask for leave there depends on when they ran. The
    /// instances were taken back by then, and the compile has changed.
    pub(in crate::ide) fn ide_drop_unused(&mut self, used: &[ProcId]) -> Vec<Diagnostic> {
        let mut errors = Vec::new();
        let mut dropped: Vec<ProcId> = Vec::new();
        let mut origins: Vec<ProcId> = Vec::new();
        let mut work: Vec<ProcId> = used.to_vec();

        if let Some(facts) = self.ed.facts_mut() {
            work.append(&mut facts.forgotten_uses);
            errors.append(&mut facts.forgotten_errors);
        }


        while let Some(id) = work.pop() {
            if dropped.contains(&id) || self.ide_gone(id) {
                continue;
            }

            let p = self.proc(id);
            let origin = p.generic.filter(|_| p.bindings.is_some());

            let Some(origin) = origin else {
                let named = self.proc(id).span != crate::source::Span::NONE;

                if named && self.ide_on_demand(id) && !self.ide_still_used(id) {
                    self.ide_unreach_library_body(id, &mut work, &mut errors);
                    dropped.push(id);
                }

                continue;
            };

            if self.ide_still_used(id) {
                continue;
            }

            let Some(facts) = self.ed.facts_mut() else {
                return errors;
            };

            for owner in [Owner::Body(id), Owner::Signature(id)] {
                work.extend(facts.selected_polymorphs.of(owner));
                work.extend(facts.tried_instances.of(owner));
                work.extend(facts.needed_bodies.of(owner));
                errors.extend(facts.errors_of(owner));
                facts.retract(owner);
            }

            facts.polymorph_summaries = None;
            facts.gone.insert(id);
            dropped.push(id);

            if !origins.contains(&origin) {
                origins.push(origin);
            }
        }

        for &origin in &origins {
            self.pr.procs[origin.0 as usize]
                .instances
                .retain(|_, instance| !dropped.contains(instance));
        }

        // The procedure a call instantiated had no sketch: it has one when its last instance goes.
        if self
            .ed
            .facts()
            .is_some_and(|facts| !facts.sketch_runs.is_empty())
        {
            self.ide_sketch_origins(&origins);
        }

        errors
    }

    /// Makes the library procedure `id`, whose body only what an edit took away used, as it is in
    /// a program that never reached it: the facts of its body go, and it has no target and no
    /// body to check until something uses it again. What it used is added to `work`.
    fn ide_unreach_library_body(
        &mut self,
        id: ProcId,
        work: &mut Vec<ProcId>,
        errors: &mut Vec<Diagnostic>,
    ) {
        if let Some(facts) = self.ed.facts_mut() {
            for owner in [Owner::Body(id), Owner::Signature(id)] {
                work.extend(facts.selected_polymorphs.of(owner));
                work.extend(facts.tried_instances.of(owner));
                work.extend(facts.needed_bodies.of(owner));
                errors.extend(facts.errors_of(owner));
                facts.retract(owner);
            }

            facts.forget_lifetime_body(id);
        }

        if let Some(crate::sema::procs::ProcTarget::Func(func)) = self.proc(id).target {
            self.pr.func_procs.remove(&func);
        }

        let p = &mut self.pr.procs[id.0 as usize];

        p.target = None;
        p.body_state = BodyState::NotNeeded;
    }
}
