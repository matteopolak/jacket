//! Taking recorded facts back, those of an owner or of a piece of text, and moving the rest to
//! where an edit put their text. `retract` and `rebase` name every table of `IdeFacts`, so the
//! compiler points here when one is added.
use super::{IdeFacts, IdeRef, IdeWhat, MemberIndex, holding};
use crate::diagnostics::Diagnostic;
use crate::fxhash::HashSet;
use crate::ide::SketchRun;
use crate::ide::owned::{Contributions, Keyed, Located, OwnedLog, OwnedSet, Owner};
use crate::ide::removals::Removals;
use crate::sema::scope::EntityId;
use crate::sema::value::ProcId;
use crate::source::Span;

/// Takes back the references of the owners `gone` takes. Those of the sketches stay where they
/// are among the others.
fn retract_refs(
    refs: &mut OwnedLog<IdeRef>,
    sketch_runs: &mut [SketchRun],
    removals: &mut Removals,
    gone: impl Fn(Owner) -> bool + Copy,
) {
    for mark in sketch_runs
        .iter_mut()
        .flat_map(|run| std::iter::once(&mut run.from).chain(run.to.as_mut()))
    {
        mark.refs -= refs.count_before(gone, mark.refs);
    }

    for (start, length) in refs.stretches_of(gone) {
        removals.push(start, length);
    }

    refs.retract_all(gone);
}

impl IdeFacts {
    /// Drops the facts of the text at `span`, whichever owner recorded them: what the check of a
    /// declaration an edit replaces left under the owners that no longer exist as such (the
    /// audit, the top level).
    pub(crate) fn forget_within(&mut self, span: Span) {
        // The places of the facts it dropped, ascending.
        fn drop_in<T: Located>(log: &mut OwnedLog<T>, span: Span) -> Vec<usize> {
            let mut at: Vec<usize> = log
                .in_files(|f| f == span.file)
                .filter(|(_, item)| {
                    item.location()
                        .is_some_and(|l| span.start <= l.start && l.end <= span.end)
                })
                .map(|(i, _)| i)
                .collect();

            at.sort_unstable();

            for &i in at.iter().rev() {
                log.remove(i);
            }

            at
        }

        let dropped = drop_in(&mut self.refs, span);

        // The sketches' references stay where they are among the others: what went in front of
        // them moves their marks.
        for mark in self
            .sketch_runs
            .iter_mut()
            .flat_map(|run| std::iter::once(&mut run.from).chain(run.to.as_mut()))
        {
            mark.refs -= dropped.partition_point(|&i| i < mark.refs);
        }

        // What a body's failed attempt reported at the text that goes, or in a note pointing
        // there, is not kept for its next attempt to find again.
        for errors in self.provisional_errors.values_mut() {
            errors.retain(|d| {
                let inside =
                    |s: Span| s.file == span.file && span.start <= s.start && s.end <= span.end;

                !(inside(d.span) || d.notes.iter().any(|(s, _)| inside(*s)))
            });
        }

        self.audited.retain(|(_, d)| {
            let inside =
                |s: Span| s.file == span.file && span.start <= s.start && s.end <= span.end;

            !(inside(d.span) || d.notes.iter().any(|(s, _)| inside(*s)))
        });
        drop_in(&mut self.scopes, span);
        drop_in(&mut self.calls, span);
        drop_in(&mut self.interpolation_notes, span);
        drop_in(&mut self.note_reader_notes, span);
        self.enum_decls.retain(|_, at| {
            !(at.file == span.file && span.start <= at.start && at.end <= span.end)
        });
        self.visible_calls.take();
    }

    /// Whether a body other than `id` failed with an error at text `inside` holds.
    pub(crate) fn another_failed_at(&self, id: ProcId, inside: &dyn Fn(Span) -> bool) -> bool {
        let recorded = self
            .errors
            .iter_owned()
            .filter_map(|(owner, e)| match owner {
                Owner::Body(by) => Some((by, e)),
                _ => None,
            });
        let audited = self.audited.iter().map(|(by, e)| (*by, e));
        let provisional = self
            .provisional_errors
            .iter()
            .flat_map(|(by, errors)| errors.iter().map(|e| (*by, e)));

        recorded
            .chain(audited)
            .chain(provisional)
            .any(|(by, e)| by != id && inside(e.span))
    }

    /// The errors recorded for `owner`, with those the audit found in its body.
    pub(crate) fn errors_of(&self, owner: Owner) -> Vec<Diagnostic> {
        let audited = match owner {
            Owner::Body(id) => Some(id),
            _ => None,
        };

        self.errors
            .of(owner)
            .cloned()
            .chain(
                self.audited
                    .iter()
                    .filter(move |(by, _)| Some(*by) == audited)
                    .map(|(_, error)| error.clone()),
            )
            .collect()
    }

    /// Takes back the references to any of `entities`, whoever recorded them.
    pub(crate) fn retract_references_to(&mut self, entities: &HashSet<EntityId>) {
        let names = |r: &IdeRef| {
            matches!(r.what, IdeWhat::Entity(e) if entities.contains(&e))
                || r.alias.is_some_and(|e| entities.contains(&e))
        };

        // Last first, so the places of those still to go do not move.
        for at in (0..self.refs.len()).rev() {
            if !names(&self.refs[at]) {
                continue;
            }

            for mark in self
                .sketch_runs
                .iter_mut()
                .flat_map(|run| std::iter::once(&mut run.from).chain(run.to.as_mut()))
            {
                if at < mark.refs {
                    mark.refs -= 1;
                }
            }

            self.ref_removals.push(at, 1);
            self.refs.remove(at);
        }
    }

    /// Takes back the references, scopes, calls and errors, the longest lists, that `bodies`
    /// recorded: each one's own `retract`, which has the rest to take back, then goes past none.
    pub(crate) fn retract_lists(&mut self, bodies: &HashSet<ProcId>) {
        let gone = |by: Owner| matches!(by, Owner::Body(id) if bodies.contains(&id));

        retract_refs(
            &mut self.refs,
            &mut self.sketch_runs,
            &mut self.ref_removals,
            gone,
        );
        self.scopes.retract_all(gone);

        if !self.calls.retract_all(gone).is_empty() {
            for &id in bodies {
                self.call_spans.retract(Owner::Body(id));
            }

            self.visible_calls.take();
        }

        for (start, length) in self.errors.stretches_of(gone) {
            self.error_removals.push(start, length);
        }

        self.errors.retract_all(gone);
    }

    /// Takes back everything `owner` recorded, so it can be checked again.
    pub fn retract(&mut self, owner: Owner) {
        self.failures.retain(|(o, ..)| *o != owner);

        for proc in self.probed_by.remove(&owner).unwrap_or_default() {
            if let Some(probed) = self.probes.get_mut(&proc) {
                probed.askers.remove(&owner);

                if probed.askers.is_empty() {
                    self.forget_probe(proc);
                }
            }
        }

        if let Owner::Signature(proc) = owner {
            self.forget_probe(proc);
        }

        let Self {
            refs,
            scopes,
            expansion_notes,
            insert_sources,
            calls,
            call_spans,
            visible_calls,
            interpolation_notes,
            note_reader_notes,
            callees,
            passed,
            selected_polymorphs,
            tried_instances,
            struct_instances,
            needed_bodies,
            lookups,
            macro_returners,
            for_expansions,
            loop_hints,
            failed_runs,
            inferred_expected,
            type_names,
            param_names,
            sketch_runs,
            stand_ins,
            stand_in_members,
            expanded_macros,
            failed_exprs,
            sketch_signatures,
            skipped,
            static_branches,
            ainfo_notes,
            assigned,
            addr_taken,
            body_evals,
            dead_runs,
            refused,
            exprs,
            casts,
            operator_homes,
            used,
            failed_locals,
            used_imports,
            receivers,
            receiver_sets,
            instances,
            fields,
            member_uses,
            members_by_position,
            errors,
            audited,
            provisional_errors,
            // Taken back above, with the questions about parameters.
            failures: _,
            probes: _,
            probed_by: _,
            // What the facts were asked to record, not facts.
            under: _,
            virtual_root: _,
            outside: _,
            files: _,
            wanted: _,
            keep_insert_text: _,
            output: _,
            lint: _,
            untrusted: _,
            // Kept by procedure, or about the program: whoever changes one of those says so.
            missing_modules: _,
            trees: _,
            rebase_runs: _,
            failed_body_lits: _,
            failed_index: _,
            failed_dirty: _,
            filter_targets: _,
            polymorph_summaries: _,
            gone: _,
            forgotten_uses: _,
            unplaced: _,
            forgotten_errors: _,
            error_removals,
            ref_removals,
            sketched: _,
            lifetime_bodies: _,
            lifetime_globals: _,
            lifetime_procedure_globals: _,
            lifetime_reach: _,
            lifetime_files: _,
            closed_calls: _,
            failed_entities: _,
            ran_funcs: _,
            ran_procs: _,
            run_failed: _,
            parse_errors: _,
            shadowed: _,
            untracked_duplicates: _,
            clashing: _,
            half_edited: _,
            enum_decls: _,
            // Numbering, and what only the check that is running reads.
            expansion_clock: _,
            ainfo_clock: _,
            last_entity: _,
            last_using_member: _,
            owner: _,
            sketch_root: _,
            sketching: _,
            sketch_types: _,
            sketch_tried: _,
            // A lint compile's, which no edit takes back.
            keep_lexed: _,
            lexed: _,
        } = self;

        exprs.retract(owner);
        casts.retract(owner);
        operator_homes.retract(owner);
        receivers.retract(owner);
        fields.retract(owner);
        callees.retract(owner);
        passed.retract(owner);
        ainfo_notes.retract(owner);
        assigned.retract(owner);
        addr_taken.retract(owner);
        used.retract(owner);
        failed_locals.retract(owner);
        used_imports.retract(owner);
        expanded_macros.retract(owner);
        macro_returners.retract(owner);
        selected_polymorphs.retract(owner);
        tried_instances.retract(owner);
        struct_instances.retract(owner);
        needed_bodies.retract(owner);
        lookups.retract(owner);

        for (start, length) in errors.stretches_of(|by| by == owner) {
            error_removals.push(start, length);
        }

        errors.retract(owner);
        expansion_notes.retract(owner);
        interpolation_notes.retract(owner);
        note_reader_notes.retract(owner);
        type_names.retract(owner);
        param_names.retract(owner);
        failed_runs.retract(owner);
        inferred_expected.retract(owner);
        skipped.retract(owner);
        scopes.retract(owner);
        refused.retract(owner);
        insert_sources.retract(owner);
        stand_ins.retract(owner);
        stand_in_members.retract(owner);
        sketch_signatures.retract(owner);
        static_branches.retract(owner);
        body_evals.retract(owner);
        dead_runs.retract(owner);
        failed_exprs.retain(|_, by| *by != owner);

        if member_uses.has(owner) {
            member_uses.retract(owner);
            *members_by_position.get_mut() = MemberIndex::default();
        }

        for_expansions.retract(owner);
        loop_hints.retract(owner);
        instances.retract(owner);
        receiver_sets.retract(owner);

        if refs.has(owner) {
            retract_refs(refs, sketch_runs, ref_removals, |by| by == owner);
        }

        if calls.has(owner) {
            calls.retract(owner);
            call_spans.retract(owner);
            visible_calls.take();
        }

        if let Owner::Body(id) = owner {
            audited.retain(|(by, _)| *by != id);
            provisional_errors.remove(&id);
            // Checking the body makes what the editor asked of its calls before it again.
            self.retract(Owner::Callees(id));
            self.forget_lifetime_body(id);
        }
    }

    /// Move every span of the file `r` rebases to the file's text now (see
    /// `Compiler::ide_rebase_file`); the indexes built from spans start over. The facts of the
    /// other files are not read, but for the diagnostics, whose notes can name any file, and
    /// the readers of notes, which have no place (`log_all`). `assigned` holds nothing here:
    /// it is kept only while a body is checked (`forget_values`).
    pub(crate) fn rebase(&mut self, r: &mut crate::ide::rebase::Rebase<'_>) {
        use crate::ide::rebase::{Rebase, Respan, rekey_fact, rekey_map, rekey_set};

        fn log<T: Respan + Located>(log: &mut OwnedLog<T>, r: &mut Rebase<'_>) {
            log.rewrite(r, Rebase::takes, |r, item| item.respan(r));
        }

        fn log_all<T: Respan + Located>(log: &mut OwnedLog<T>, r: &mut Rebase<'_>) {
            log.rewrite(r, |_, _| true, |r, item| item.respan(r));
        }

        fn by_span<K: Respan + Keyed, V: Respan>(c: &mut Contributions<K, V>, r: &mut Rebase<'_>) {
            c.respan(r, Rebase::takes, rekey_fact, |r, v| v.respan(r));
        }

        fn set<T: Respan + Keyed>(s: &mut OwnedSet<T>, r: &mut Rebase<'_>) {
            s.respan(r, Rebase::takes, rekey_fact);
        }

        let Self {
            missing_modules,
            refs,
            filter_targets,
            scopes,
            expansion_notes,
            insert_sources,
            calls,
            call_spans,
            visible_calls,
            interpolation_notes,
            note_reader_notes,
            callees,
            passed,
            polymorph_summaries,
            for_expansions,
            loop_hints,
            last_entity,
            failed_runs,
            type_names,
            param_names,
            sketch_types,
            sketch_tried,
            failed_exprs,
            skipped,
            static_branches,
            ainfo_notes,
            body_evals,
            dead_runs,
            lifetime_bodies,
            lifetime_files,
            refused,
            exprs,
            casts,
            operator_homes,
            receivers,
            receiver_sets,
            instances,
            fields,
            member_uses,
            members_by_position,
            errors,
            audited,
            provisional_errors,
            failures,
            probes,
            parse_errors,
            shadowed,
            enum_decls,
            inferred_expected,
            // What the facts were asked to record.
            under: _,
            virtual_root: _,
            outside: _,
            files: _,
            wanted: _,
            keep_insert_text: _,
            output: _,
            lint: _,
            untrusted: _,
            // Moved with the syntax they hold, by the walk that calls this.
            trees: _,
            failed_body_lits: _,
            // Holds no place in the source.
            rebase_runs: _,
            failed_index: _,
            failed_dirty: _,
            expansion_clock: _,
            selected_polymorphs: _,
            tried_instances: _,
            struct_instances: _,
            needed_bodies: _,
            lookups: _,
            gone: _,
            forgotten_uses: _,
            unplaced: _,
            macro_returners: _,
            sketch_runs: _,
            sketched: _,
            stand_ins: _,
            stand_in_members: _,
            expanded_macros: _,
            sketch_root: _,
            sketching: _,
            sketch_signatures: _,
            ainfo_clock: _,
            addr_taken: _,
            lifetime_globals: _,
            lifetime_procedure_globals: _,
            lifetime_reach: _,
            closed_calls: _,
            failed_entities: _,
            ran_funcs: _,
            ran_procs: _,
            run_failed: _,
            owner: _,
            used: _,
            failed_locals: _,
            used_imports: _,
            last_using_member: _,
            probed_by: _,
            untracked_duplicates: _,
            clashing: _,
            half_edited: _,
            // Held only while a body is checked (`forget_values`).
            assigned: _,
            // Handed to the caller as taken back by the edit that collected them.
            forgotten_errors: _,
            // Positions in the lists, which moving spans leaves alone.
            error_removals: _,
            ref_removals: _,
            keep_lexed: _,
            lexed: _,
        } = self;

        rekey_map(missing_modules, r, |m, r| m.error.respan(r));
        rekey_map(filter_targets, r, |_, _| {});
        log(refs, r);
        log(scopes, r);
        by_span(expansion_notes, r);
        by_span(insert_sources, r);
        log(calls, r);
        set(call_spans, r);
        visible_calls.take();
        log(interpolation_notes, r);
        log_all(note_reader_notes, r);
        by_span(callees, r);
        by_span(passed, r);
        polymorph_summaries.respan(r);
        by_span(for_expansions, r);
        by_span(loop_hints, r);
        *last_entity = None;
        by_span(failed_runs, r);
        by_span(type_names, r);
        set(param_names, r);
        rekey_map(sketch_types, r, |_, _| {});
        rekey_set(sketch_tried, r);
        rekey_map(failed_exprs, r, |_, _| {});
        log(skipped, r);
        by_span(static_branches, r);
        by_span(ainfo_notes, r);
        by_span(body_evals, r);
        by_span(dead_runs, r);

        for id in holding(lifetime_files, |f| r.takes(Some(f))) {
            if let Some(body) = lifetime_bodies.get_mut(&id) {
                body.respan(r);
            }
        }

        let file = r.file();
        let moved: Vec<ProcId> = lifetime_files
            .extract_if(|f, _| *f != file && r.is_of(*f) && !r.probing())
            .flat_map(|(_, ids)| ids)
            .collect();

        if !moved.is_empty() {
            let ids = lifetime_files.entry(file).or_default();

            for id in moved {
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
        }

        log(refused, r);
        by_span(exprs, r);
        by_span(casts, r);
        by_span(operator_homes, r);
        by_span(receivers, r);
        by_span(receiver_sets, r);
        by_span(instances, r);
        by_span(fields, r);
        set(member_uses, r);
        *members_by_position.get_mut() = MemberIndex::default();
        log_all(errors, r);

        for errors in provisional_errors.values_mut() {
            errors.respan(r);
        }

        for (_, error) in audited {
            error.respan(r);
        }

        parse_errors.respan(r);

        for shadowed in shadowed {
            shadowed.respan(r);
        }

        for span in enum_decls.values_mut() {
            span.respan(r);
        }

        by_span(inferred_expected, r);

        for (_, span, _) in failures {
            span.respan(r);
        }

        for probed in probes.values_mut() {
            probed.respan(r);
        }
    }
}
