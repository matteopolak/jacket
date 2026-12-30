//! Checking every body for an editor analysis, and noting branches that did or did not run.
use super::facts::{IdeRef, IdeWhat};
use super::member_notes::names_target;
use crate::ast;
use crate::diagnostics::{Code, Diagnostic};
use crate::fxhash::HashSet;
use crate::ide::span_index::IndexMark;
use crate::ide::{Owner, Recorder};
use crate::sema::procs::BodyState;
use crate::sema::scope::{EntityId, EntityKind, EntityState, Resolved, ScopeId, ScopeKind};
use crate::sema::value::ProcId;
use crate::sema::{Compiler, Result, Value};
use crate::source::Span;
use crate::types::TypeId;
use crate::types::TypeKind;

/// What an audit of declarations found (`Compiler::ide_audit_entities`).
#[derive(Default)]
pub(super) struct Declared {
    pub(super) errors: Vec<Diagnostic>,
    /// The structs it tried to lay out.
    laid_out: crate::fxhash::HashSet<crate::types::StructId>,
    /// Those it did lay out, and the names that declare them.
    types: Vec<(TypeId, EntityId)>,
    /// The procedures it asked the bodies of.
    pub(super) procs: Vec<ProcId>,
}

impl Compiler {
    /// After compiling for an editor: check every procedure body and top-level declaration of
    /// the recorded files, not just what the program reaches. Returns errors from declarations
    /// and independent statements (a body that fails does not stop the others, and
    /// a declaration another one depends on reports its own error once, at its own span).
    pub fn ide_check_all(&mut self) -> Vec<Diagnostic> {
        let frame = self.ide_enter(Owner::Audit);
        let errors = self.check_all_declarations();

        self.ide_leave(frame);
        errors
    }

    /// Before a body that failed is tried again: take back what the failed attempt recorded.
    /// With both attempts' records a use would resolve to two declarations of one local.
    /// Returns what `ide_index_body` needs after the new attempt, or `None` for a first try.
    ///
    /// A sketch that reaches a body of the program takes nothing back: what the sketch records
    /// is hidden from lookups, so the facts of the real attempt are the ones they answer from.
    pub(crate) fn ide_take_back_failed_body(&mut self, id: ProcId) -> Option<Option<IndexMark>> {
        let ide = self.ed.facts()?;
        let before_the_sketches = ide
            .sketch_runs
            .last()
            .filter(|_| ide.sketching)
            .is_some_and(|run| (id.0 as usize) < run.from.procs);

        if before_the_sketches || !ide.failed_body_lits.contains_key(&id) {
            return None;
        }

        let index = self.ide_index_mark(Some(Owner::Body(id)));

        self.ed.facts_mut()?.retract(Owner::Body(id));

        Some(index)
    }

    /// Before `bodies` that failed are all tried again: takes back their longest lists of facts in
    /// one pass, where doing it before each attempt passes the whole program's facts every time.
    /// Leaves it to the attempts when an index follows what each of them changes.
    pub(crate) fn ide_take_back_failed_bodies(&mut self, bodies: &[ProcId]) {
        if self.ide_index_mark(None).is_some() {
            return;
        }

        let epoch = self.lower_epoch();
        let Some(ide) = self.ed.facts().filter(|ide| !ide.sketching) else {
            return;
        };
        let retried: HashSet<ProcId> = bodies
            .iter()
            .copied()
            .filter(|id| {
                // One that failed in this epoch may be parked instead, and keeps its facts.
                ide.failed_body_lits.contains_key(id)
                    && self.proc(*id).body_state == BodyState::Queued
                    && self
                        .pr
                        .lenient_failures
                        .get(id)
                        .is_none_or(|(at, _)| *at != epoch)
            })
            .collect();

        if retried.len() > 1
            && let Some(ide) = self.ed.facts_mut()
        {
            ide.retract_lists(&retried);
        }
    }

    /// Bring the index up to what checking the body of `id` recorded, from `mark`.
    pub(crate) fn ide_index_body(&mut self, id: ProcId, mark: Option<IndexMark>) {
        let lit = self.proc(id).lit.clone();
        let files = std::iter::once(lit.header.span.file).chain(lit.body_span().map(|s| s.file));

        self.ide_index_follow(mark, files);
    }

    /// Check the body of `id` again, as after its text changed: what the body recorded is taken
    /// back first, so the facts end as a fresh compile would leave them. Needs the body to have
    /// been checked before (it keeps its function and signature).
    pub fn ide_recheck_body(&mut self, id: ProcId) -> Result<()> {
        let index = self.ide_index_mark(Some(Owner::Body(id)));
        // Checking the body declares its constants again, as new entities: what the old ones
        // recorded (a name in `p :: #procedure_of_call f(x)`) is not what a fresh check leaves.
        let scopes: crate::fxhash::HashSet<ScopeId> =
            self.ed.facts().map_or_else(Default::default, |facts| {
                facts
                    .scopes
                    .of(Owner::Body(id))
                    .map(|&(_, scope)| scope)
                    .collect()
            });
        let mut declared: Vec<Owner> = Vec::new();

        // The lambdas the body wrote are made again too, in the scopes of the new check: the
        // old ones stay in the compiler's tables, their text replaced or read by nothing.
        let lambdas: Vec<Span> = self
            .pr
            .anonymous_procs
            .iter()
            .filter(|((_, scope), _)| scopes.contains(scope))
            .map(|(_, &lambda)| self.proc(lambda).span)
            .collect();

        for span in lambdas {
            self.ide_forget_lambdas(span);
        }

        for scope in scopes {
            for ids in self.scope_all_names(scope).values() {
                declared.extend(
                    ids.iter()
                        .filter(|&&e| self.entity(e).scope == scope)
                        .map(|&e| Owner::Entity(e)),
                );
            }
        }

        let Some(ide) = self.ed.facts_mut() else {
            return Ok(());
        };

        // A procedure an edit took away (or made again from its declaration) has no body to
        // check: the compile keeps it in its tables, and its facts stay retracted.
        if ide.gone.contains(&id) {
            return Ok(());
        }

        ide.retract(Owner::Body(id));

        // What the body's last check warned of, or rejected (`Compiler::reject`), is made again
        // by this one when it still holds: what lies in the body, and a missing return, which is
        // reported at the header. What else the header was warned of stays with it.
        let lit = &self.proc(id).lit;
        let (header, body) = (lit.header.span, lit.body_span());

        self.diag.warnings.retain(|w| {
            let in_body = body.is_some_and(|b| {
                w.span.file == b.file && b.start <= w.span.start && w.span.end <= b.end
            });

            !(in_body || w.code == Code::ProcNotAllControl && w.span == header)
        });
        let Some(ide) = self.ed.facts_mut() else {
            return Ok(());
        };

        for owner in declared {
            ide.retract(owner);
        }

        // Checking the body makes the structs it declares again, as new structs: what the old
        // ones recorded of their fields is not what a fresh check leaves.
        if let Some(body) = self.proc(id).lit.body_span() {
            let local: Vec<Owner> = self
                .ide_structs_within(body)
                .into_iter()
                .map(Owner::Layout)
                .collect();

            if let Some(ide) = self.ed.facts_mut() {
                for owner in local {
                    ide.retract(owner);
                }
            }
        }

        self.pr.procs[id.0 as usize].body_state = BodyState::Queued;
        let result = self.lower_body(id);

        // A body that fails is reported as the drain of the queue reports it.
        if let Err(error) = &result {
            // A declaration that asked for compile-time code before remembers that none runs.
            if error.code == Code::CompileClosed
                && let Some(facts) = self.ed.facts_mut()
            {
                facts.closed_calls += 1;
            }

            self.ed.errors([(id, &**error)]);
        }

        self.ide_index_body(id, index);
        result
    }

    /// The audit `ide_check_all` runs under its own owner.
    fn check_all_declarations(&mut self) -> Vec<Diagnostic> {
        let mut errors: Vec<Diagnostic> = Vec::new();

        if let Some(ide) = self.ed.facts_mut() {
            errors.append(&mut ide.take_errors());
        } else {
            return errors;
        }

        // Normal compilation has ended (possibly before finish_program). The IDE
        // audit has a complete source snapshot: no metaprogram is still supplying
        // placeholders. Use the compiler's existing finalization rule so a failed
        // generator cannot stay speculative and recreate nested procedures forever.
        self.epochs.placeholders_final = true;

        let mut audit = Declared {
            errors,
            ..Declared::default()
        };

        self.ide_audit_imports();
        let mut declared = self.ns.entities.len();

        if !self.ide_audit_entities(0..declared, &mut audit) {
            return audit.errors;
        }

        // The members `#add_context` declares are laid out with the context, which a program
        // does when it first needs it: a program that never does leaves them without facts
        // (the editor's rename of one) unless this lays it out too.
        if let Some(span) = self
            .ns
            .add_contexts
            .first()
            .map(|(decl, _)| decl.span)
            .filter(|span| self.ide_wants(span.file))
            && let Ok(t) = self.context_type(span)
            && let TypeKind::Struct(s) = *self.ty.types.kind(t)
            && audit.laid_out.insert(s)
            && let Err(e) = self.layout_struct(s, span)
        {
            audit.errors.push(*e);
        }

        // The instances of polymorphic structs the program made are laid out when something needs
        // them whole (a type's information, built when a library body is lowered), which may be
        // after the editor answers: lay them out here, so the facts of their fields are the same
        // whenever a request asks. Their errors are the ones that use of them reports.
        let instances: Vec<(crate::types::StructId, Span)> = (0..self.ty.types.structs.len())
            .map(|i| crate::types::StructId(i as u32))
            .filter(|&s| {
                let info = self.ty.types.struct_info(s);

                !info.poly_args.is_empty() && !audit.laid_out.contains(&s)
            })
            .map(|s| (s, self.ty.types.struct_info(s).span))
            .collect();
        let before = (
            self.ed.error_mark(),
            self.diag.warnings.len(),
            self.diag.deferred_errors.len(),
        );

        for (s, span) in instances {
            if self.ide_wants(span.file) && audit.laid_out.insert(s) {
                let _ = self.layout_struct(s, span);
            }
        }

        self.ed.forget_errors(before.0);

        self.diag.warnings.truncate(before.1);
        self.diag.deferred_errors.truncate(before.2);

        self.ide_evaluate_defaults(&mut audit);
        let mut procs = 0;

        if !self.ide_audit_procs(&mut procs, &mut audit) {
            return audit.errors;
        }

        audit.errors.extend(self.drain_bodies_lenient().map(|e| *e));

        // The bodies checked just now declare names of their own, and resolving one can ask
        // for more bodies. Those that failed are left out: checking one again would declare its
        // names again, without end.
        let mut set_aside = Vec::new();

        while declared < self.ns.entities.len() {
            let made = declared..self.ns.entities.len();

            declared = made.end;
            set_aside.append(&mut self.pr.take_failed_bodies());

            if !self.ide_audit_entities(made, &mut audit) {
                return audit.errors;
            }

            self.ide_evaluate_defaults(&mut audit);

            if !self.ide_audit_procs(&mut procs, &mut audit) {
                return audit.errors;
            }

            audit.errors.extend(self.drain_bodies_lenient().map(|e| *e));
        }

        self.pr.body_queue.extend(set_aside);
        self.ide_note_bodiless(0);
        let mut failed: Vec<_> = self
            .pr
            .lenient_failures_list()
            .into_iter()
            .filter(|e| self.ide_wants(e.span.file))
            .collect();

        failed.sort_by_key(|e| (e.span.file.0, e.span.start));
        audit.errors.extend(failed);

        if let Some(ide) = self.ed.facts_mut() {
            audit.errors.append(&mut ide.take_errors());
        }

        let _ = self.ide_note_never_returns();
        audit.errors
    }

    /// Resolves the declarations among the entities numbered `ids` that nothing has used, those in
    /// procedure bodies too, then lays out the structs they declare. `false` when the check was
    /// stopped, whose error is then the last one.
    pub(super) fn ide_audit_entities(
        &mut self,
        ids: std::ops::Range<usize>,
        audit: &mut Declared,
    ) -> bool {
        for i in ids.clone() {
            let id = EntityId(i as u32);

            if let Err(stop) = self.check_not_stopped(self.entity(id).span) {
                audit.errors.push(*stop);
                return false;
            }

            let e = self.entity(id);
            let (scope, span) = (e.scope, e.span);

            if !matches!(e.kind, EntityKind::Decl { .. } | EntityKind::Import(_))
                || !matches!(e.state, EntityState::Unresolved)
                || !self.ide_wants(span.file)
                || self.in_probed_expansion(scope)
            {
                continue;
            }

            // A record constant may depend on type_of of an earlier field.
            // Match ordinary unreferenced checking: establish the containing
            // record's fields before resolving its member constants.
            let result = if let ScopeKind::Struct(t) = self.scope(scope).kind
                && let TypeKind::Struct(s) = self.ty.types.kind(t).clone()
            {
                self.layout_struct(s, span)
                    .and_then(|()| self.resolve_entity(id))
            } else {
                self.resolve_entity(id)
            };

            if let Err(e) = result {
                audit.errors.push(*e);
            }
        }

        // A struct with a member of an unknown type fails when it is laid out. Each struct is
        // tried once: a layout that fails re-evaluates its member types, and what that
        // creates (instances, bound constants) would otherwise be laid out in turn without end.
        for i in ids {
            let id = EntityId(i as u32);

            if let Err(stop) = self.check_not_stopped(self.entity(id).span) {
                audit.errors.push(*stop);
                return false;
            }

            let e = self.entity(id);
            let span = e.span;

            if let EntityState::Done(Resolved::Const {
                value: Value::Type(t),
                ..
            }) = e.state
                && let TypeKind::Struct(s) = *self.ty.types.kind(t)
                && self.ty.types.struct_info(s).poly_args.is_empty()
                && self.ide_wants(span.file)
                && audit.laid_out.insert(s)
            {
                match self.layout_struct(s, span) {
                    Ok(()) => audit.types.push((t, id)),
                    Err(e) => audit.errors.push(*e),
                }
            }
        }

        true
    }

    /// Loads the imports the compile did not reach: it stops at the first that fails, and each of
    /// the others has its own error to report.
    fn ide_audit_imports(&mut self) {
        for scope in (0..self.ns.scopes.len()).map(|i| ScopeId(i as u32)) {
            for index in 0..self.scope(scope).imports.len() {
                if self.ide_wants(self.scope(scope).imports[index].import.span.file) {
                    let _ = self.lookup_import(scope, index);
                }
            }
        }
    }

    /// Queues the bodies of the procedures numbered `next` and up that nothing has used, and moves
    /// `next` past them. `false` when the check was stopped, whose error is then the last one.
    pub(super) fn ide_audit_procs(&mut self, next: &mut usize, audit: &mut Declared) -> bool {
        while let Some(id) = self.pr.next_from(next) {
            if let Err(stop) = self.check_not_stopped(self.proc(id).span) {
                audit.errors.push(*stop);
                return false;
            }

            // Header classification resolves names and can run compile-time code. Apply
            // the recording policy before starting independent audit work; actual calls
            // still resolve their selected dependencies through the normal checker.
            if !self.ide_wants(self.proc(id).span.file) {
                continue;
            }

            // `t: *Table` makes a procedure polymorphic, which is only known once names
            // resolve (a compile that stopped early may not have asked yet).
            let _ = self.refresh_implicit_poly(id);
            let p = self.proc(id);
            let span = p.span;

            if p.is_poly
                // A concrete instance is not a source declaration. Matching may
                // cache it before rejecting a candidate, or prefer another overload.
                // Actual uses queue their bodies through proc_func; auditing a
                // NotNeeded instance here would impose a body obligation on a call
                // that never selected it. Keep the cache for later selected uses.
                || p.bindings.is_some()
                || p.is_macro
                // A procedure an abandoned probe made is not the program's; a use queues its body.
                || p.probed_body
                || !p.lit.has_body()
                || p.body_state != crate::sema::procs::BodyState::NotNeeded
            {
                continue;
            }

            if let Err(e) = self.proc_func(id, span) {
                audit.errors.push(*e);
            }

            audit.procs.push(id);
        }

        true
    }

    /// Evaluates the field defaults of the structs `audit` laid out, for their facts (`void` in
    /// `t: Type = void` is a type either way) and, of those a compile checks though nothing uses
    /// them, their errors. Of the others it keeps quiet, as compilation does: it evaluates their
    /// defaults when a value of the struct is first made.
    pub(super) fn ide_evaluate_defaults(&mut self, audit: &mut Declared) {
        for (t, id) in std::mem::take(&mut audit.types) {
            if self.ty.default_images.contains_key(&t) {
                continue;
            }

            let span = self.entity(id).span;

            if self.checks_declared_struct(id) {
                audit
                    .errors
                    .extend(self.default_initializer(t, span).err().map(|e| *e));
                continue;
            }

            let quiet = (
                self.ed.error_mark(),
                self.diag.warnings.len(),
                self.diag.deferred_errors.len(),
            );
            let _ = self.default_initializer(t, span);

            self.ed.forget_errors(quiet.0);

            self.diag.warnings.truncate(quiet.1);
            self.diag.deferred_errors.truncate(quiet.2);
        }
    }

    /// Procedures without a body (`#foreign`, `#elsewhere`, `#compiler`): no body declares
    /// their parameters, so their names are recorded from the signature, as is the library
    /// `#foreign` names. Of the procedures from number `first` on: a declaration edit notes the
    /// ones it made.
    pub(super) fn ide_note_bodiless(&mut self, first: usize) {
        let ids: Vec<ProcId> = self.pr.ids().skip(first).collect();

        for id in ids {
            if !self.ide_wants(self.proc(id).span.file) {
                continue;
            }

            let _ = self.refresh_implicit_poly(id);
            let p = self.proc(id);

            if p.is_poly || p.lit.has_body() {
                continue;
            }

            let (span, scope, header) = (p.span, p.scope, p.lit.header.clone());

            if !self.ide_wants(span.file) {
                continue;
            }

            // What the signature reads is the signature's: an edit of the library's declaration
            // makes it again.
            let frame = self.ide_enter(Owner::Signature(id));

            if let Ok(sig) = self.signature(id, span) {
                for (param, sp) in header.params.iter().zip(&sig.params) {
                    if let Some(name) = param.name.filter(|n| n.span.end > n.span.start) {
                        self.ide_note_param_name(name.span, name.name, sp.ty);
                    }
                }
            }

            if let Some(lib) = header.foreign.as_ref().and_then(|f| f.library)
                && let Ok(ids) = self.lookup(scope, lib.name)
                && let [lib_id] = ids[..]
                && let Some(ide) = self.ed.facts_mut()
            {
                ide.push_ref(IdeRef {
                    span: lib.span,
                    what: IdeWhat::Entity(lib_id),
                    ty: TypeId::VOID,
                    decl: false,
                    alias: None,
                });
            }

            self.ide_leave(frame);
        }
    }

    /// An `#if` took its then branch (`taken`) or its else branch: note whether each arm ran,
    /// for the editor to fade the ones no evaluation took, then `ide_note_skipped`. An arm
    /// spans its header too (`#if cond`, `else`), so a faded arm fades as a whole.
    pub(crate) fn ide_note_branches(&mut self, s: &ast::StaticIfStmt, taken: bool) {
        let (ran, faded, skipped) = if taken {
            (Some(s.then_arm), s.else_arm, &s.else_branch)
        } else {
            (s.else_arm, Some(s.then_arm), &s.then_branch)
        };

        let by_target = self.epochs.condition_read_target;

        for (arm, ran) in [(ran, true), (faded, false)] {
            if let Some(arm) = arm {
                self.ide_note_arm(arm, ran, by_target);
            }
        }

        self.ide_note_skipped(&s.cond, skipped);
    }

    /// The code at `span`, a branch of an `#if`, `if`, `ifx` or the body of a `while`, was
    /// checked as running (`ran`) or as skipped by a constant condition. Evaluations merge: a
    /// branch is faded only when none of them ran it.
    pub(crate) fn ide_note_ran(&mut self, span: Span, ran: bool) {
        self.ide_note_arm(span, ran, false);
    }

    /// `ide_note_ran`, for an arm of an `#if` whose condition did (`by_target`) or did not read
    /// the target or the build.
    fn ide_note_arm(&mut self, span: Span, ran: bool, by_target: bool) {
        if self.ed.is_live()
            && !self.ed.sketching()
            && self.ide_wants(span.file)
            && let Some(ide) = self.ed.facts_mut()
        {
            ide.note_branch(span, ran, by_target);
        }
    }

    /// `#if cond` skipped `branch`: when `cond` asks about the target, record where, so the
    /// language server can ask a compile for another target about that code.
    pub(crate) fn ide_note_skipped(&mut self, cond: &ast::Expr, branch: &[ast::Stmt]) {
        let (Some(first), Some(last)) = (branch.first(), branch.last()) else {
            return;
        };

        if !self.ed.is_live() || !self.ide_wants(first.span.file) || !names_target(cond) {
            return;
        }

        let span = first.span.to(last.span);

        if let Some(ide) = self.ed.facts_mut() {
            ide.skipped.push(ide.owner, span);
        }
    }
}
