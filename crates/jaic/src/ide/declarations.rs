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
use crate::ide::Owner;
use crate::intern::Sym;
use crate::sema::Compiler;
use crate::sema::procs::BodyState;
use crate::sema::scope::{EntityId, EntityKind, EntityState, Resolved, ScopeId};
use crate::sema::value::ProcId;
use crate::source::{FileId, Span};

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

        let mut touched: Vec<(ScopeId, Sym)> = Vec::new();
        let mut declare_errors: Vec<Diagnostic> = Vec::new();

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

        self.ide_recheck_all(&mut out);
        out.errors.extend(declare_errors);
        Ok(out)
    }

    /// The entities of `file` declared by the declaration at `span`.
    fn ide_declared_by(&self, file: FileId, span: Span) -> Vec<EntityId> {
        let Some(scopes) = self.ide_declaring_scopes(file) else {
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

    /// Takes back what the editor recorded for a declaration that is going: its resolution,
    /// and the body and signature of the procedure it made.
    fn ide_forget_entity(&mut self, id: EntityId) {
        let made = match &self.entity(id).state {
            EntityState::Done(Resolved::Proc(p)) => Some(*p),
            _ => None,
        };

        if let Some(facts) = self.ed.facts_mut() {
            facts.retract(Owner::Entity(id));

            if let Some(p) = made {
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
