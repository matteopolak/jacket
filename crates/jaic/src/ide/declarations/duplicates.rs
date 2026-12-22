//! Names taken twice. A check of the program declares the first of the declarations of a name
//! that the source holds and reports the error at each later one, which goes in no scope, so
//! looking a name up costs what it did. The editor keeps those declarations beside the scopes
//! (`IdeFacts::shadowed`), and an edit of the declarations of a name settles which of them is
//! in the scope: taking the first away declares the next, and one written before it takes its
//! place. Procedures that overload a name are all in the scope, in the order of the source.
use std::sync::Arc;

use super::{DeclarationEdit, DeclarationRefused};
use crate::ast;
use crate::diagnostics::Diagnostic;
use crate::few::Few;
use crate::ide::rebase::{Rebase, Respan};
use crate::intern::Sym;
use crate::sema::Compiler;
use crate::sema::scope::{
    EntityId, EntityKind, ScopeId, ScopeKind, already_declared, may_overload,
};
use crate::source::Span;

/// A top-level declaration in no scope because another has its name.
pub(crate) struct Shadowed {
    /// The scope it would be in.
    pub(crate) scope: ScopeId,
    pub(crate) name: Sym,
    /// Where the declaration is (`Decl::span`).
    span: Span,
    name_span: Span,
    /// Its place among the statements of the module, as an entity's.
    pub(crate) order: u32,
    exported: bool,
    file_private: bool,
    /// What is reported at it.
    pub(crate) error: Option<Diagnostic>,
}

impl Shadowed {
    pub(crate) fn respan(&mut self, r: &mut Rebase<'_>) {
        self.span.respan(r);
        self.name_span.respan(r);
        self.error.respan(r);
    }
}

/// What settling the names taken twice says.
#[derive(Default)]
pub(super) struct Settled {
    /// By the scope and name each is about.
    pub errors: Vec<((ScopeId, Sym), Diagnostic)>,
    pub taken_back: Vec<Diagnostic>,
}

/// A declaration of a name: the one that has an entity, or a shadowed one.
struct Candidate {
    place: (u32, u32, usize),
    entity: Option<EntityId>,
    decl: Arc<ast::Decl>,
    span: Span,
    name_span: Span,
}

impl Compiler {
    /// Keeps `decl`, which `error` refused a place in `scope`, when an edit can declare it later.
    pub(crate) fn ide_note_shadowed(
        &mut self,
        scope: ScopeId,
        decl: &Arc<ast::Decl>,
        vis: ast::ScopeKind,
        error: &Diagnostic,
    ) {
        if self.ed.facts().is_none() {
            return;
        }

        let order = self.statement_place(scope);
        let top = matches!(self.scope(scope).kind, ScopeKind::Module | ScopeKind::File);
        let written = self.ide_statement(decl.span).is_some();
        let Some(facts) = self.ed.facts_mut() else {
            return;
        };

        match (decl.names.as_slice(), order) {
            ([name], Some(order)) if top && written && !decl.using => {
                facts.shadowed.retain(|s| s.span != decl.span);
                facts.shadowed.push(Shadowed {
                    scope,
                    name: name.name,
                    span: decl.span,
                    name_span: name.span,
                    order,
                    exported: vis == ast::ScopeKind::Export,
                    file_private: vis == ast::ScopeKind::File,
                    error: Some(error.clone()),
                });
            }
            _ => facts.untracked_duplicates = true,
        }
    }

    /// The statement of an open file that declares at `span`, and its place in the file.
    fn ide_statement(&self, span: Span) -> Option<(usize, &ast::Stmt)> {
        let origin = self.ide_origin_file(span.file);
        let tree = self.ed.facts()?.trees.get(&origin)?;

        tree.file
            .stmts
            .iter()
            .enumerate()
            .find(|(_, s)| matches!(&s.kind, ast::StmtKind::Decl(d) if d.span == span))
    }

    pub(super) fn ide_shadowed_spans(&self) -> impl Iterator<Item = Span> + '_ {
        self.ed
            .facts()
            .into_iter()
            .flat_map(|facts| facts.shadowed.iter().map(|s| s.span))
    }

    pub(super) fn ide_shadowed_count(&self) -> usize {
        self.ed.facts().map_or(0, |facts| facts.shadowed.len())
    }

    pub(super) fn ide_is_shadowed(&self, span: Span) -> bool {
        self.ide_shadowed_spans().any(|s| s == span)
    }

    /// The shadowed declarations at `spans`.
    pub(super) fn ide_shadowed_decls(&self, spans: &[Span]) -> Vec<Arc<ast::Decl>> {
        spans
            .iter()
            .filter(|&&span| self.ide_is_shadowed(span))
            .filter_map(|&span| match &self.ide_statement(span)?.1.kind {
                ast::StmtKind::Decl(d) => Some(d.clone()),
                _ => None,
            })
            .collect()
    }

    /// Takes out what is kept of the shadowed declaration at `span`, which goes.
    pub(super) fn ide_take_shadowed(&mut self, span: Span) -> Vec<Shadowed> {
        let Some(facts) = self.ed.facts_mut() else {
            return Vec::new();
        };
        let (gone, kept) = std::mem::take(&mut facts.shadowed)
            .into_iter()
            .partition(|s| s.span == span);

        facts.shadowed = kept;
        gone
    }

    /// The visibility the declaration at `span` has at its place.
    pub(super) fn ide_visibility_at(&self, span: Span) -> Option<ast::ScopeKind> {
        let (exported, file_private) =
            if let Some(&id) = self.ide_declared_by(span.file, span).first() {
                (self.entity(id).exported, self.entity(id).file_private)
            } else {
                let shadowed = self.ed.facts()?.shadowed.iter().find(|s| s.span == span)?;

                (shadowed.exported, shadowed.file_private)
            };

        Some(if exported {
            ast::ScopeKind::Export
        } else if file_private {
            ast::ScopeKind::File
        } else {
            ast::ScopeKind::Module
        })
    }

    /// Where a declaration stands: by its statement's order, then among those of its file that
    /// share it by the order of the text, which the file's tree keeps.
    fn ide_place(&self, order: u32, span: Span) -> (u32, u32, usize) {
        let origin = self.ide_origin_file(span.file);
        let at = self
            .ide_statement(span)
            .map_or(span.start as usize, |s| s.0);

        (order, origin.0, at)
    }

    /// The edits that leave in its scope, for each of `names`, what a check of the program
    /// would: none when the scopes are so already, and then `settled` holds the errors.
    pub(super) fn ide_settle_names(
        &mut self,
        names: &[(ScopeId, Sym)],
        settled: &mut Settled,
    ) -> Result<Vec<DeclarationEdit>, DeclarationRefused> {
        let mut edits = Vec::new();
        let mut done: Vec<(ScopeId, Sym)> = Vec::new();

        for &(scope, name) in names {
            if done.contains(&(scope, name))
                || !matches!(self.scope(scope).kind, ScopeKind::Module | ScopeKind::File)
            {
                continue;
            }

            done.push((scope, name));

            let bound: Vec<EntityId> = self
                .scope_names(scope, name)
                .map_or_else(Vec::new, |ids| ids.iter().copied().collect());
            let is_shadowed = self.ed.facts().is_some_and(|facts| {
                facts
                    .shadowed
                    .iter()
                    .any(|s| s.scope == scope && s.name == name)
            });

            // Errors settled in an earlier round are settled again below.
            settled.errors.retain(|(about, _)| *about != (scope, name));

            if bound.len() < 2 && !is_shadowed {
                continue;
            }

            let mut candidates = Vec::new();

            for &id in &bound {
                let e = self.entity(id);
                let EntityKind::Decl {
                    decl, ..
                } = &e.kind
                else {
                    return Err(DeclarationRefused::Duplicate);
                };

                candidates.push(Candidate {
                    place: self.ide_place(e.order, decl.span),
                    entity: Some(id),
                    decl: decl.clone(),
                    span: decl.span,
                    name_span: e.span,
                });
            }

            let shadowed: Vec<(Span, Span, u32)> = self.ed.facts().map_or_else(Vec::new, |facts| {
                facts
                    .shadowed
                    .iter()
                    .filter(|s| s.scope == scope && s.name == name)
                    .map(|s| (s.span, s.name_span, s.order))
                    .collect()
            });

            for (span, name_span, order) in shadowed {
                let Some((_, stmt)) = self.ide_statement(span) else {
                    return Err(DeclarationRefused::Duplicate);
                };
                let ast::StmtKind::Decl(decl) = &stmt.kind else {
                    return Err(DeclarationRefused::Duplicate);
                };

                candidates.push(Candidate {
                    place: self.ide_place(order, span),
                    entity: None,
                    decl: decl.clone(),
                    span,
                    name_span,
                });
            }

            candidates.sort_by_key(|c| c.place);

            // Each in turn, as a load declares them: refused by the first it cannot stand with.
            let mut taken: Vec<usize> = Vec::new();
            let mut refused: Vec<(usize, Span)> = Vec::new();

            for (at, candidate) in candidates.iter().enumerate() {
                let clash = taken.iter().find(|&&other| {
                    !(may_overload(&candidates[other].decl) && may_overload(&candidate.decl))
                });

                match clash {
                    Some(&first) => refused.push((at, candidates[first].name_span)),
                    None => taken.push(at),
                }
            }

            let demoted: Vec<usize> = refused
                .iter()
                .map(|&(at, _)| at)
                .filter(|&at| candidates[at].entity.is_some())
                .collect();
            let promoted: Vec<usize> = taken
                .iter()
                .copied()
                .filter(|&at| candidates[at].entity.is_none())
                .collect();

            for &at in &demoted {
                let id = candidates[at]
                    .entity
                    .expect("a demoted declaration has one");
                let e = self.entity(id);
                let (order, exported, file_private) = (e.order, e.exported, e.file_private);

                if let Some(facts) = self.ed.facts_mut() {
                    facts.shadowed.push(Shadowed {
                        scope,
                        name,
                        span: candidates[at].span,
                        name_span: candidates[at].name_span,
                        order,
                        exported,
                        file_private,
                        error: None,
                    });
                }

                edits.push(self.ide_demote(candidates[at].span, id));
            }

            // What comes into the scope comes once what leaves it has left.
            if !demoted.is_empty() {
                continue;
            }

            for &at in &promoted {
                edits.push(self.ide_promote(candidates[at].span)?);
            }

            if !promoted.is_empty() {
                continue;
            }

            // The overloads of the name are kept in the order of the source.
            let ordered: Vec<EntityId> = taken
                .iter()
                .filter_map(|&at| candidates[at].entity)
                .collect();

            if ordered.len() > 1 && ordered != bound {
                if let Some(ids) = self.scope_names_mut(scope, name) {
                    *ids = Few::from(ordered);
                }

                self.namespace_changed(scope);
            }

            for (at, first) in refused {
                let (span, name_span) = (candidates[at].span, candidates[at].name_span);
                let error = already_declared(name, name_span, first);

                if let Some(facts) = self.ed.facts_mut()
                    && let Some(shadowed) = facts.shadowed.iter_mut().find(|s| s.span == span)
                {
                    settled
                        .taken_back
                        .extend(shadowed.error.replace(error.clone()));
                }

                settled.errors.push(((scope, name), error));
            }
        }

        Ok(edits)
    }

    /// The edit that takes the entity `id` of the declaration at `span` out of its scope. The
    /// statement stays in its file.
    fn ide_demote(&self, span: Span, id: EntityId) -> DeclarationEdit {
        DeclarationEdit {
            file: self.ide_origin_file(self.entity(id).span.file),
            removed: Some(span),
            added: None,
            shares_place: false,
            after: None,
        }
    }

    /// The edit that declares the shadowed declaration at `span`.
    fn ide_promote(&self, span: Span) -> Result<DeclarationEdit, DeclarationRefused> {
        let (_, stmt) = self
            .ide_statement(span)
            .ok_or(DeclarationRefused::Duplicate)?;
        let stmt = Arc::new(stmt.clone());
        let origin = self.ide_origin_file(span.file);
        let vis = self
            .ide_visibility_at(span)
            .ok_or(DeclarationRefused::Duplicate)?;

        Ok(DeclarationEdit {
            file: origin,
            removed: None,
            added: Some((stmt, vis)),
            shares_place: false,
            after: None,
        })
    }
}
