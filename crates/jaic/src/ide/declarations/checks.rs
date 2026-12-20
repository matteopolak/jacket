//! What an edit of declarations checks before it changes the compile: the declarations that
//! come, the names it touches, and the bodies that failed.
use super::{DeclarationEdit, DeclarationRefused};
use crate::ast;
use crate::fxhash::HashSet;
use crate::sema::Compiler;
use crate::sema::procs::BodyState;
use crate::sema::scope::{EntityId, EntityKind};
use crate::sema::value::ProcId;
use crate::source::{FileId, Span};

impl Compiler {
    /// Whether the declarations `stmts` that come in place of the entities `found` are ones an
    /// edit in place can make: names, operators, types, polymorphic procedures and `main` are
    /// what a check of the whole program decides the order or the reach of.
    pub(super) fn ide_check_arrivals(
        &self,
        origin: FileId,
        found: &[EntityId],
        stmts: &[ast::Stmt],
    ) -> Result<(), DeclarationRefused> {
        // Two that come with one name: the second is the one an error is at.
        let mut seen: HashSet<crate::intern::Sym> = HashSet::default();

        for stmt in stmts {
            if let ast::StmtKind::Decl(d) = &stmt.kind {
                for name in &d.names {
                    if !seen.insert(name.name) {
                        return Err(DeclarationRefused::Duplicate);
                    }
                }
            }
        }

        if let Some(scopes) = self.ide_declaring_scopes(origin) {
            for stmt in stmts {
                let ast::StmtKind::Decl(d) = &stmt.kind else {
                    continue;
                };

                for name in &d.names {
                    for scope in scopes {
                        let taken = self
                            .scope_names(scope, name.name)
                            .is_some_and(|ids| ids.iter().any(|id| !found.contains(id)));

                        if taken {
                            return Err(DeclarationRefused::Duplicate);
                        }
                    }
                }
            }
        }

        let operator = |decl: &ast::Decl| {
            matches!(
                decl.value.get_parsed().map(|v| &v.kind),
                Some(ast::ExprKind::Proc(lit)) if lit.header.operator.is_some()
            )
        };

        if found.iter().any(
            |&id| matches!(&self.entity(id).kind, EntityKind::Decl { decl, .. } if operator(decl)),
        ) || stmts
            .iter()
            .any(|stmt| matches!(&stmt.kind, ast::StmtKind::Decl(d) if operator(d)))
        {
            return Err(DeclarationRefused::Operator);
        }

        // A type does not become something else, and a polymorphic procedure does not come or go
        // alone (one replaced by another does): the instances and the records of the types they
        // are made from are kept by whoever made them first.
        let decl_of = |id: EntityId| match &self.entity(id).kind {
            EntityKind::Decl {
                decl, ..
            } => Some(decl.clone()),
            _ => None,
        };
        let old_decls: Vec<_> = found.iter().filter_map(|&id| decl_of(id)).collect();
        let new_decls: Vec<&ast::Decl> = stmts
            .iter()
            .filter_map(|stmt| match &stmt.kind {
                ast::StmtKind::Decl(d) => Some(&**d),
                _ => None,
            })
            .collect();
        let count = |f: &dyn Fn(&ast::Decl) -> bool| {
            (
                old_decls.iter().filter(|d| f(d)).count(),
                new_decls.iter().filter(|d| f(d)).count(),
            )
        };
        let (old_types, new_types) = count(&declares_type);
        let (old_polys, new_polys) = count(&declares_polymorph);

        if old_types != new_types || old_polys != new_polys {
            return Err(DeclarationRefused::Type);
        }

        let is_proc = |decl: &ast::Decl| {
            matches!(
                decl.value.get_parsed().map(|v| &v.kind),
                Some(ast::ExprKind::Proc(_))
            )
        };

        if old_decls
            .iter()
            .any(|d| self.ide_declarations_read_by_metaprogram(is_proc(d)))
            || new_decls
                .iter()
                .any(|d| self.ide_declarations_read_by_metaprogram(is_proc(d)))
        {
            return Err(DeclarationRefused::ReadByMetaprogram);
        }

        // `main` stays a procedure: one that comes or goes changes what the program reaches.
        let is_main = |name: &str| name == "main";
        let had_main = found
            .iter()
            .any(|&id| is_main(self.entity(id).name.as_str()));
        let mut has_main = false;
        let mut main_is_proc = true;

        for stmt in stmts {
            if let ast::StmtKind::Decl(d) = &stmt.kind
                && d.names.iter().any(|n| is_main(n.name.as_str()))
            {
                has_main = true;
                main_is_proc &= matches!(
                    d.value.get_parsed().map(|v| &v.kind),
                    Some(ast::ExprKind::Proc(_))
                );
            }
        }

        // The entry point's signature is checked once, at the end of a check of the program.
        let header_text = |decl: &ast::Decl| match decl.value.get_parsed().map(|v| &v.kind) {
            Some(ast::ExprKind::Proc(lit)) => Some(
                self.src
                    .sources
                    .snippet(lit.header.span)
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" "),
            ),
            _ => None,
        };
        let main_header = |decls: Vec<&ast::Decl>| {
            decls
                .into_iter()
                .find(|d| d.names.iter().any(|n| is_main(n.name.as_str())))
                .and_then(header_text)
        };

        if had_main != has_main
            || !main_is_proc
            || main_header(old_decls.iter().map(|d| &**d).collect())
                != main_header(new_decls.clone())
        {
            return Err(DeclarationRefused::EntryPoint);
        }

        Ok(())
    }

    /// The names the edits take away and declare: those whose meaning changes (a declaration of
    /// the same text does not), and all of them.
    pub(super) fn ide_names_touched(
        &self,
        edits: &[DeclarationEdit],
    ) -> (Vec<String>, Vec<String>) {
        let mut gone: Vec<(String, String)> = Vec::new();
        let mut come: Vec<(String, String)> = Vec::new();

        for edit in edits {
            if let Some(span) = edit.removed {
                for id in self.ide_declared_by(edit.file, span) {
                    gone.push((
                        self.entity(id).name.as_str().to_string(),
                        self.src.sources.snippet(span).to_string(),
                    ));
                }
            }

            if let Some((stmt, _)) = &edit.added
                && let ast::StmtKind::Decl(d) = &stmt.kind
            {
                for name in &d.names {
                    come.push((
                        name.name.as_str().to_string(),
                        self.src.sources.snippet(d.span).to_string(),
                    ));
                }
            }
        }

        let same = |pair: &(String, String), others: &[(String, String)]| others.contains(pair);

        let changed = gone
            .iter()
            .filter(|p| !same(p, &come))
            .chain(come.iter().filter(|p| !same(p, &gone)))
            .map(|(name, _)| name.clone())
            .collect();
        let all = gone
            .iter()
            .chain(&come)
            .map(|(name, _)| name.clone())
            .collect();

        (changed, all)
    }

    /// The text of each procedure in a file the editor checks whole whose body failed partway,
    /// or whose signature failed so that the body was not checked at all.
    pub(super) fn ide_failed_bodies(&mut self) -> Vec<(Span, bool)> {
        let mut unchecked: Vec<(ProcId, Span)> = Vec::new();

        for (id, p) in self.pr.iter() {
            if p.is_poly || p.is_macro || p.bindings.is_some() || !p.lit.has_body() {
                continue;
            }

            let end = p.lit.body_span().map_or(p.span.end, |b| b.end);
            let whole = Span {
                end: end.max(p.span.end),
                ..p.span
            };

            match p.body_state {
                BodyState::Queued if self.pr.lenient_failures.contains_key(&id) => {
                    unchecked.push((id, whole));
                }
                BodyState::NotNeeded if !self.ide_gone(id) => unchecked.push((id, whole)),
                _ => {}
            }
        }

        let mut failed = Vec::new();

        for (id, whole) in unchecked {
            let broken = self.pr.lenient_failures.contains_key(&id)
                || self.signature(id, self.proc(id).span).is_err();

            if broken && self.ide_wants(whole.file) {
                failed.push((whole, self.pr.lenient_failures.contains_key(&id)));
            }
        }

        failed
    }

    /// Whether the text at `span` has one of `names` as a word.
    pub(super) fn ide_mentions(&self, span: Span, names: &[String]) -> bool {
        if span.file.0 as usize >= self.src.sources.len() {
            return true;
        }

        self.src
            .sources
            .snippet(span)
            .split(|c: char| !(c.is_alphanumeric() || c == '_'))
            .any(|word| names.iter().any(|n| n == word))
    }
}

/// Whether `decl` declares a procedure with a polymorphic parameter or result.
pub(super) fn declares_polymorph(decl: &ast::Decl) -> bool {
    use crate::sema::procs::model::has_poly;

    matches!(
        decl.value.get_parsed().map(|v| &v.kind),
        Some(ast::ExprKind::Proc(lit))
            if lit.header.params.iter().any(|p| p.baked || p.ty.as_ref().is_some_and(has_poly))
                || lit.header.returns.iter().any(|r| r.ty.as_ref().is_some_and(has_poly))
    )
}

/// Whether `decl` declares a struct, union or enum.
pub(super) fn declares_type(decl: &ast::Decl) -> bool {
    matches!(
        decl.value.get_parsed().map(|v| &v.kind),
        Some(ast::ExprKind::Struct(_) | ast::ExprKind::Enum(_))
    )
}
