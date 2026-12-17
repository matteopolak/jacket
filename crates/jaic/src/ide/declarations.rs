//! Edits to the top-level declarations of a finished compile: a declaration is added, removed
//! or replaced, and only the bodies that looked up its name are checked again.
//!
//! A declaration enters a scope through the same call that declares it when a file loads
//! (`declare_stmt`), at the place its statement has in the source, so the entity is the one a
//! fresh compile would make. Leaving unbinds the name. Either changes the namespace, which the
//! caches of lookups are keyed by, so none keeps an answer for the old set of names.
//!
//! While the editor records, each body notes the names it looks up and the scope it looks from
//! (`IdeFacts::lookups`). The bodies an edit touches are those that looked up one of its names
//! from a scope that can see the scope the declaration lives in.
use std::sync::Arc;

use crate::ast;
use crate::diagnostics::Diagnostic;
use crate::fxhash::HashSet;
use crate::ide::{Owner, Recorder};
use crate::intern::Sym;
use crate::sema::procs::BodyState;
use crate::sema::scope::{EntityId, EntityKind, EntityState, Resolved, ScopeId, ScopeKind};
use crate::sema::value::ProcId;
use crate::sema::{Compiler, Value};
use crate::source::{FileId, Span};
use crate::types::TypeKind;

/// One change to the top-level declarations of a file.
#[derive(Clone, Debug)]
pub struct DeclarationEdit {
    pub file: FileId,
    /// The span of the declaration that goes (`Decl::span`), if one does.
    pub removed: Option<Span>,
    /// The declaration that comes, if one does, and the visibility it has at its place
    /// (`#scope_file`, `#scope_export` or `#scope_module` before it). When it replaces one, it
    /// takes the place of the old.
    pub added: Option<(Arc<ast::Stmt>, ast::ScopeKind)>,
}

/// Why an edit could not be made in place; the caller checks the whole program instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeclarationRefused {
    /// The compile records no editor facts, or the file is not one of its files.
    NotRecorded,
    /// The statement to add is not a declaration (an `#import`, `#if`, `#run`, ... changes more
    /// than names).
    NotADeclaration,
    /// No declaration of the file is at the span to remove.
    NoSuchDeclaration,
    /// The text of the declaration that comes is not one declaration, or the one that goes has a
    /// syntax error recorded: a check of the whole program says what is wrong.
    Syntax,
    /// The syntax tree of the file is shared with another compile, so it cannot take the new
    /// declaration in place of the old.
    SharedTree,
    /// Checking again what the edit touched asked for compile-time code to run, which a finished
    /// compile cannot do: the compile has taken in part of the edit and answers for neither text.
    NeedsCompileTime,
    /// The declaration that comes runs compile-time code or loads source: a fresh check of the
    /// program is the one that does that.
    RunsCode,
    /// A type (a struct, a union, an enum) or a polymorphic procedure is what goes or what comes:
    /// what a check made from it (the instances, what `#modify` returned) is keyed by a type or
    /// a procedure that is new, and making that again asks compile-time code to run.
    Type,
}

impl DeclarationRefused {
    /// Whether the compile was changed before the edit was refused, so it can no longer be kept.
    pub fn changed_compile(self) -> bool {
        matches!(self, Self::NeedsCompileTime)
    }
}

/// What a set of edits did.
#[derive(Debug, Default)]
pub struct DeclarationsEdited {
    /// The bodies checked again, the dependents of the names the edits touched first, then what
    /// their checks queued.
    pub bodies: Vec<ProcId>,
    /// The errors of those bodies now.
    pub errors: Vec<Diagnostic>,
    /// The errors they had before, which the compile no longer has.
    pub taken_back: Vec<Diagnostic>,
    /// Where each of those bodies is (its whole procedure), for a caller that keeps the errors of
    /// a compile to drop what lies in them: they were checked again and `errors` is what is left.
    pub spans: Vec<Span>,
}

impl Compiler {
    /// Notes that the body being checked looks `name` up from `scope`.
    #[inline]
    pub(crate) fn ide_note_lookup(&mut self, scope: ScopeId, name: Sym) {
        if let Some(facts) = self.ed.facts_mut()
            && matches!(facts.owner, Owner::Body(_))
        {
            let owner = facts.owner;

            facts.lookups.insert(owner, (scope, name));
        }
    }

    /// The scopes a lookup from `start` can reach declarations in: `start`, the scopes around
    /// it, and the modules those import (and the modules those import, for `using`).
    fn ide_reachable(&self, start: ScopeId) -> HashSet<ScopeId> {
        let mut seen = HashSet::default();
        let mut work = vec![start];

        while let Some(scope) = work.pop() {
            if !seen.insert(scope) {
                continue;
            }

            let s = self.scope(scope);

            work.extend(s.parent);
            work.extend(s.inserted_into);
            work.extend(s.fallbacks.iter().copied());

            for import in &s.imports {
                if let Some(module) = import.module {
                    work.push(self.ns.modules[module.0 as usize].scope);
                }
            }
        }

        seen
    }

    /// The bodies that looked up `name` from a scope that can see declarations of `scope`: what
    /// adding or removing a declaration of `name` there can change the check of.
    #[must_use]
    pub fn ide_bodies_looking_up(&self, scope: ScopeId, name: Sym) -> Vec<ProcId> {
        let Some(facts) = self.ed.facts() else {
            return Vec::new();
        };
        let mut bodies: Vec<ProcId> = Vec::new();

        for &(from, looked) in facts.lookups.keys() {
            if looked != name || !self.ide_reachable(from).contains(&scope) {
                continue;
            }

            for owner in facts.lookups.owners_of(&(from, looked)) {
                if let Owner::Body(id) = owner
                    && !bodies.contains(&id)
                {
                    bodies.push(id);
                }
            }
        }

        bodies.sort_by_key(|id| id.0);
        bodies
    }

    /// The scopes a file's top-level declarations are in: its own and its module's.
    fn ide_declaring_scopes(&self, file: FileId) -> Option<[ScopeId; 2]> {
        let info = self.src.files.iter().find(|f| f.id == file)?;

        Some([info.scope, self.ns.modules[info.module.0 as usize].scope])
    }

    /// Applies `edits` to the finished compile and checks again the bodies that looked up a name
    /// they touched. An edit that is refused changes nothing, nor do the ones after it.
    pub fn ide_edit_declarations(
        &mut self,
        edits: &[DeclarationEdit],
    ) -> Result<DeclarationsEdited, DeclarationRefused> {
        if self.ed.facts().is_none() {
            return Err(DeclarationRefused::NotRecorded);
        }

        // Everything is checked before anything changes.
        for edit in edits {
            self.ide_declaring_scopes(edit.file)
                .ok_or(DeclarationRefused::NotRecorded)?;

            if let Some((stmt, _)) = &edit.added
                && !matches!(stmt.kind, ast::StmtKind::Decl(_))
            {
                return Err(DeclarationRefused::NotADeclaration);
            }

            if let Some(span) = edit.removed
                && self.ide_declared_by(edit.file, span).is_empty()
            {
                return Err(DeclarationRefused::NoSuchDeclaration);
            }
        }

        // What lowering the library's bodies asks of compile-time code is not the edit's doing:
        // let it settle before counting what the edit asks.
        self.lower_deferred_bodies();
        let closed_before = self.ed.facts().map_or(0, |facts| facts.closed_calls);
        let refused_before = self.ct.interp.refused_calls();
        let mut touched: Vec<(ScopeId, Sym)> = Vec::new();
        let mut declare_errors: Vec<Diagnostic> = Vec::new();
        // What the edits declared, which a fresh check would resolve though nothing uses it.
        let mut made: Vec<EntityId> = Vec::new();
        // The procedures from here on are the edit's: a check of what looked a name up may make
        // the one the name now means before the audit.
        let procs_before = self.pr.procs.len();

        for edit in edits {
            let [file_scope, module_scope] = self
                .ide_declaring_scopes(edit.file)
                .ok_or(DeclarationRefused::NotRecorded)?;
            let mut order = None;

            if let Some(span) = edit.removed {
                for id in self.ide_declared_by(edit.file, span) {
                    let e = self.entity(id);
                    let (scope, name) = (e.scope, e.name);

                    order = Some(e.order);
                    self.ide_forget_entity(id);
                    self.unbind_name(scope, name, id);
                    touched.push((scope, name));
                }

                self.ide_forget_procs_within(span);
            }

            if let Some((stmt, vis)) = &edit.added {
                let before = self.ns.entities.len();
                let order = order.unwrap_or_else(|| self.statement_order(module_scope, 0));

                // A declaration that fails to declare (a name taken twice) is the check's
                // error to report, as it is for a file that loads.
                let declared = self.in_statement(order, module_scope, file_scope, |c| {
                    c.declare_stmt(module_scope, file_scope, stmt, *vis)
                });

                if let Err(error) = declared {
                    declare_errors.push(*error);
                }

                for i in before..self.ns.entities.len() {
                    let e = &self.ns.entities[i];

                    touched.push((e.scope, e.name));
                    made.push(EntityId(i as u32));
                }
            }
        }

        let mut out = DeclarationsEdited::default();
        let mut seen = HashSet::default();

        for (scope, name) in touched {
            for body in self.ide_bodies_looking_up(scope, name) {
                if seen.insert(body) && self.body_was_checked(body) {
                    out.bodies.push(body);
                }
            }
        }

        // A body that runs code or declares more is checked again as part of a whole program.
        if out.bodies.iter().any(|&id| {
            self.proc(id)
                .lit
                .body()
                .is_some_and(|b| super::replace::runs_code(&b.stmts))
        }) {
            return Err(DeclarationRefused::NeedsCompileTime);
        }

        self.ide_recheck_all(&mut out);
        out.errors.extend(declare_errors);
        out.errors
            .extend(self.ide_audit_declared(&made, procs_before));
        // What the lints read of the library is lowered next (`lower_deferred_bodies`); doing it
        // here shows whether it asks compile-time code to run, which a finished compile cannot.
        self.lower_deferred_bodies();
        out.spans = out
            .bodies
            .iter()
            .map(|&id| {
                let p = self.proc(id);
                let end = p.lit.body_span().map_or(p.span.end, |b| b.end);

                Span {
                    end: end.max(p.span.end),
                    ..p.span
                }
            })
            .collect();
        // A failure remembered from a check that ran after the compile closed is the same thing:
        // it is what code that has to run reads like.
        let closed = crate::interp::CLOSED;

        if out.errors.iter().any(|e| e.message.contains(closed))
            || self.ct.interp.refused_calls() != refused_before
            || self
                .ed
                .facts()
                .is_some_and(|facts| facts.closed_calls != closed_before)
        {
            return Err(DeclarationRefused::NeedsCompileTime);
        }

        Ok(out)
    }

    /// Resolves what the edits declared and checks the bodies of the procedures they made, as the
    /// audit of a whole program does for what nothing reaches. Returns the errors found.
    fn ide_audit_declared(&mut self, made: &[EntityId], procs_before: usize) -> Vec<Diagnostic> {
        // What the program already had recorded is not this audit's to answer.
        let kept = self
            .ed
            .facts_mut()
            .map_or_else(Vec::new, |ide| ide.errors.take_all());
        let frame = self.ed.enter(Owner::Audit);
        let mut errors = Vec::new();
        let mut checked = Vec::new();
        let queued = self.pr.body_queue.len();

        for &id in made {
            let e = self.entity(id);
            let (scope, span) = (e.scope, e.span);

            if !matches!(e.kind, EntityKind::Decl { .. })
                || !matches!(e.state, EntityState::Unresolved)
                || !self.ide_wants(span.file)
            {
                continue;
            }

            let result = if let ScopeKind::Struct(t) = self.scope(scope).kind
                && let TypeKind::Struct(s) = self.ty.types.kind(t).clone()
            {
                self.layout_struct(s, span)
                    .and_then(|()| self.resolve_entity(id))
            } else {
                self.resolve_entity(id)
            };

            if let Err(e) = result {
                errors.push(*e);
            }
        }

        for &id in made {
            let e = self.entity(id);
            let span = e.span;
            let ty = match &e.state {
                EntityState::Done(Resolved::Const {
                    value: Value::Type(t),
                    ..
                }) => Some(*t),
                _ => None,
            };

            if let Some(t) = ty
                && let TypeKind::Struct(s) = *self.ty.types.kind(t)
                && self.ty.types.struct_info(s).poly_args.is_empty()
                && self.ide_wants(span.file)
                && let Err(e) = self.layout_struct(s, span)
            {
                errors.push(*e);
            }
        }

        for i in 0..self.pr.procs.len() {
            let id = ProcId(i as u32);

            // The procedures this edit made, and nothing the program had before it.
            let file = self.proc(id).span.file;
            let wanted = self.ide_wants(file);
            let p = self.proc(id);
            let fresh = i >= procs_before;

            if !fresh
                || !wanted
                || p.is_poly
                || p.bindings.is_some()
                || p.is_macro
                || !p.lit.has_body()
                || p.body_state != BodyState::NotNeeded
            {
                continue;
            }

            let span = p.span;

            if let Err(e) = self.proc_func(id, span) {
                errors.push(*e);
            }

            checked.push(id);
        }

        // The bodies the checks above queued are lowered now, as the end of a check does.
        while self.pr.body_queue.len() > queued {
            let Some(next) = self.pr.body_queue.pop() else {
                break;
            };

            if self.proc(next).body_state == BodyState::Queued {
                let _ = self.ide_recheck_body(next);

                checked.push(next);
            }
        }

        self.ed.leave(frame);

        if let Some(ide) = self.ed.facts_mut() {
            errors.extend(ide.take_errors());

            // The errors the program already had stay where they were.
            for (owner, error) in kept {
                ide.errors.push(owner, error);
            }

            for id in checked {
                errors.extend(ide.errors.retract(Owner::Body(id)));
            }
        }

        errors
    }

    /// The span of the top-level declaration of `file` (a file of the compile or a segment
    /// holding a replaced declaration) that has `start..end` strictly inside it: an edit at either edge
    /// adds or takes away text beside the declaration, not in it.
    pub fn ide_declaration_containing(&self, file: FileId, start: u32, end: u32) -> Option<Span> {
        let scopes = self.ide_declaring_scopes(self.ide_origin_file(file))?;
        let mut found: Option<Span> = None;

        for scope in scopes {
            for ids in self.scope_all_names(scope).values() {
                for &id in ids {
                    if let EntityKind::Decl {
                        decl, ..
                    } = &self.entity(id).kind
                        && decl.span.file == file
                        && decl.span.start < start
                        && end < decl.span.end
                    {
                        found = Some(decl.span);
                    }
                }
            }
        }

        found
    }

    /// The file a segment was cut from, or `file` when it is not a segment.
    fn ide_origin_file(&self, file: FileId) -> FileId {
        self.src
            .sources
            .get(file)
            .segment_of()
            .map_or(file, |segment| segment.of)
    }

    /// Replaces the declaration at `removed` by the one written at `range` of `text` (the
    /// document as it is now), which the compile reads as a segment of its own, as a replaced
    /// body is. Nothing changes when the replacement is refused.
    pub fn ide_replace_declaration(
        &mut self,
        removed: Span,
        text: &Arc<str>,
        range: std::ops::Range<usize>,
    ) -> Result<DeclarationsEdited, DeclarationRefused> {
        let origin = self.ide_origin_file(removed.file);
        let found = self.ide_declared_by(removed.file, removed);
        let inside =
            |s: Span| s.file == removed.file && removed.start <= s.start && s.end <= removed.end;

        // A declaration that is half written has syntax errors of its own, which the check of the
        // whole program reports.
        if self.ed.facts().is_none() || found.is_empty() {
            return Err(DeclarationRefused::NoSuchDeclaration);
        }

        if self
            .ed
            .facts()
            .is_some_and(|facts| facts.parse_errors.iter().any(|d| inside(d.span)))
        {
            return Err(DeclarationRefused::Syntax);
        }

        // The file's tree holds the old declaration until it is swapped for the new one.
        if let Some(tree) = self
            .ed
            .facts_mut()
            .and_then(|facts| facts.trees.get_mut(&origin))
            && Arc::get_mut(tree).is_none()
        {
            return Err(DeclarationRefused::SharedTree);
        }

        let made_a_type_or_poly = found.iter().any(|&id| match &self.entity(id).state {
            EntityState::Done(Resolved::Const {
                value: Value::Type(_),
                ..
            }) => true,
            EntityState::Done(Resolved::Proc(p)) => {
                let p = self.proc(*p);

                p.is_poly || p.is_macro || !p.instances.is_empty()
            }
            _ => false,
        });

        let written_as_a_type = |decl: &ast::Decl| {
            matches!(
                decl.value.get_parsed().map(|v| &v.kind),
                Some(ast::ExprKind::Struct(_) | ast::ExprKind::Enum(_))
            )
        };
        let was_a_type = found.iter().any(|&id| {
            matches!(&self.entity(id).kind, EntityKind::Decl { decl, .. } if written_as_a_type(decl))
        });

        if made_a_type_or_poly || was_a_type || text[range.clone()].contains('$') {
            return Err(DeclarationRefused::Type);
        }

        let first = self.entity(found[0]);
        let vis = if first.exported {
            ast::ScopeKind::Export
        } else if first.file_private {
            ast::ScopeKind::File
        } else {
            ast::ScopeKind::Module
        };
        let (file, first_line, last_line) = self.block_lines(removed);
        let path = self.src.sources.get(removed.file).path.clone();
        let source = crate::source::SourceFile::segment(
            path,
            text.clone(),
            file,
            (first_line, last_line),
            range.start,
        );
        let segment = self.src.sources.add_file(source);
        let stmt = crate::parser::parse_decl_range(segment, text, range.clone(), None)
            .map_err(|_| DeclarationRefused::Syntax)?;

        if matches!(&stmt.kind, ast::StmtKind::Decl(d) if written_as_a_type(d)) {
            return Err(DeclarationRefused::Type);
        }

        if super::replace::runs_code(std::slice::from_ref(&stmt)) {
            return Err(DeclarationRefused::RunsCode);
        }

        let lines = text[range].matches('\n').count() as u32 + 1;

        self.src
            .sources
            .replace_lines(file, first_line, last_line, lines);
        self.diag
            .warnings
            .retain(|w| !(inside(w.span) || w.notes.iter().any(|(s, _)| inside(*s))));

        if let Some(facts) = self.ed.facts_mut() {
            facts.parse_errors.retain(|d| !inside(d.span));
            facts.forget_within(removed);

            if let Some(tree) = facts.trees.get_mut(&origin).and_then(Arc::get_mut) {
                tree.diagnostics.retain(|d| !inside(d.span));

                // The tree reads as a fresh parse of the text now would: the new declaration
                // stands where the old one did.
                for old in &mut tree.file.stmts {
                    if matches!(&old.kind, ast::StmtKind::Decl(d) if d.span == removed) {
                        old.clone_from(&stmt);
                    }
                }
            }
        }

        self.ide_edit_declarations(&[DeclarationEdit {
            file: origin,
            removed: Some(removed),
            added: Some((Arc::new(stmt), vis)),
        }])
    }

    /// The entities of `file` declared by the declaration at `span`.
    fn ide_declared_by(&self, file: FileId, span: Span) -> Vec<EntityId> {
        let Some(scopes) = self.ide_declaring_scopes(self.ide_origin_file(file)) else {
            return Vec::new();
        };
        let mut found = Vec::new();

        for scope in scopes {
            for ids in self.scope_all_names(scope).values() {
                for &id in ids {
                    if let EntityKind::Decl {
                        decl, ..
                    } = &self.entity(id).kind
                        && decl.span == span
                        && !found.contains(&id)
                    {
                        found.push(id);
                    }
                }
            }
        }

        found.sort_by_key(|id| id.0);
        found
    }

    /// Takes back the procedures written inside the text that goes (those in its body, and the
    /// instances of them), which the compile keeps in its tables with the text gone.
    fn ide_forget_procs_within(&mut self, span: Span) {
        let inside: Vec<ProcId> = self
            .pr
            .ids()
            .filter(|&id| {
                let p = self.proc(id).span;

                p.file == span.file && span.start <= p.start && p.end <= span.end
            })
            .collect();

        if let Some(facts) = self.ed.facts_mut() {
            for p in inside {
                facts.gone.insert(p);
                facts.retract(Owner::Body(p));
                facts.retract(Owner::Signature(p));
            }
        }
    }

    /// Takes back what the editor recorded for a declaration that is going: its resolution,
    /// and the body and signature of the procedure it made.
    fn ide_forget_entity(&mut self, id: EntityId) {
        let made = match &self.entity(id).state {
            EntityState::Done(Resolved::Proc(p)) => Some(*p),
            _ => None,
        };
        // A struct it made had its members laid out under an owner of their own.
        let laid_out = match &self.entity(id).state {
            EntityState::Done(Resolved::Const {
                value: Value::Type(t),
                ..
            }) => match *self.ty.types.kind(*t) {
                TypeKind::Struct(s) => Some(s),
                _ => None,
            },
            _ => None,
        };

        if let Some(facts) = self.ed.facts_mut() {
            facts.retract(Owner::Entity(id));

            if let Some(s) = laid_out {
                facts.retract(Owner::Layout(s));
            }

            if let Some(p) = made {
                facts.gone.insert(p);
                facts.retract(Owner::Body(p));
                facts.retract(Owner::Signature(p));
            }
        }
    }

    /// Checks `out.bodies` again, then the bodies their checks queued.
    fn ide_recheck_all(&mut self, out: &mut DeclarationsEdited) {
        let queued = self.pr.body_queue.len();
        let first = out.bodies.clone();
        let before: Vec<Diagnostic> = self.ed.facts().map_or_else(Vec::new, |facts| {
            first
                .iter()
                .flat_map(|&id| {
                    facts
                        .errors
                        .of(Owner::Body(id))
                        .cloned()
                        .collect::<Vec<_>>()
                })
                .collect()
        });

        out.taken_back = before;

        for id in first {
            let _ = self.ide_recheck_body(id);
        }

        while self.pr.body_queue.len() > queued {
            let Some(next) = self.pr.body_queue.pop() else {
                break;
            };

            if !out.bodies.contains(&next) && self.proc(next).body_state == BodyState::Queued {
                out.bodies.push(next);

                let _ = self.ide_recheck_body(next);
            }
        }

        if let Some(ide) = self.ed.facts_mut() {
            out.errors = out
                .bodies
                .iter()
                .flat_map(|&id| ide.errors.retract(Owner::Body(id)))
                .collect();
        }
    }
}
