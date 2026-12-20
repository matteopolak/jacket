//! What an edit of declarations checks before it changes the compile: the declarations that
//! come, the names it touches, and the bodies that failed.
use std::sync::Arc;

use super::{DeclarationEdit, DeclarationRefused};
use crate::ast;
use crate::fxhash::HashSet;
use crate::ide::Owner;
use crate::sema::Compiler;
use crate::sema::procs::BodyState;
use crate::sema::scope::{EntityId, EntityKind};
use crate::sema::value::ProcId;
use crate::source::{FileId, Span};

impl Compiler {
    /// Narrows an edit of the declarations at `removed` (`block`, written at `range` of `text`
    /// now) to the declarations that change: those at either end of the block whose text and
    /// the text between them is what it was stay in the compile as they are. Returns what is
    /// left to replace, and the last declaration kept at the front, which what comes in place
    /// of nothing follows. Without such declarations, the edit as it was asked for.
    ///
    /// A pasted procedure then leaves the declaration before it alone, and with it everything
    /// that was checked against it.
    pub(super) fn ide_trim_unchanged(
        &self,
        removed: &[Span],
        block: Span,
        text: &Arc<str>,
        range: std::ops::Range<usize>,
    ) -> (Vec<Span>, Span, std::ops::Range<usize>, Option<Span>) {
        let whole = (removed.to_vec(), block, range.clone(), None);

        // A block replaced before is replaced whole, as the map of the text keeps it.
        if self.src.sources.get(block.file).segment_of().is_some() {
            return whole;
        }

        let Ok((stmts, _)) = jaic_syntax::parser::parse_stmts_range_noting(
            crate::ast::relocate::PLACEHOLDER_FILE,
            text,
            range.clone(),
        ) else {
            return whole;
        };
        let news: Vec<Span> = stmts
            .iter()
            .filter_map(|stmt| match &stmt.kind {
                ast::StmtKind::Decl(d) => Some(d.span),
                _ => None,
            })
            .collect();

        if news.len() != stmts.len() {
            return whole;
        }

        let text_at = |span: Span| text.get(span.start as usize..span.end as usize);
        let same = |old: Span, new: Span| text_at(new) == Some(self.src.sources.snippet(old));
        let most = removed.len().min(news.len());
        let mut front = 0;

        while front < most && same(removed[front], news[front]) {
            front += 1;
        }

        // The text up to the last declaration kept must be the same too: what lies between
        // the declarations and before the first.
        while front > 0 {
            let old = Span {
                end: removed[front - 1].end,
                ..block
            };

            if text.get(range.start..news[front - 1].end as usize)
                == Some(self.src.sources.snippet(old))
            {
                break;
            }

            front -= 1;
        }

        let mut back = 0;

        while back < most - front.min(most)
            && same(
                removed[removed.len() - 1 - back],
                news[news.len() - 1 - back],
            )
        {
            back += 1;
        }

        while back > 0 {
            let old = Span {
                start: removed[removed.len() - back].start,
                ..block
            };

            if text.get(news[news.len() - back].start as usize..range.end)
                == Some(self.src.sources.snippet(old))
            {
                break;
            }

            back -= 1;
        }

        if front == 0 && back == 0 {
            return whole;
        }

        let start = if front > 0 {
            removed[front - 1].end
        } else {
            block.start
        };
        let end = if back > 0 {
            removed[removed.len() - back].start
        } else {
            block.end
        };
        let (from, to) = (
            if front > 0 {
                news[front - 1].end as usize
            } else {
                range.start
            },
            if back > 0 {
                news[news.len() - back].start as usize
            } else {
                range.end
            },
        );
        let left = &removed[front..removed.len() - back];

        // Nothing to go and nothing to stand beside: the edit is as it was asked for.
        if (left.is_empty() && front == 0) || start >= end || from > to {
            return whole;
        }

        (
            left.to_vec(),
            Span {
                start,
                end,
                ..block
            },
            from..to,
            (front > 0).then(|| removed[front - 1]),
        )
    }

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
    pub(super) fn ide_failed_bodies(&mut self) -> Vec<(Span, Option<ProcId>)> {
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
                failed.push((
                    whole,
                    self.pr.lenient_failures.contains_key(&id).then_some(id),
                ));
            }
        }

        failed
    }

    /// Whether a body that failed (see `ide_failed_bodies`) names one of `names` that it did not
    /// look up before it failed: the edit would find the lookups it made, and not the rest.
    /// A body whose signature failed (`None`) looked nothing up.
    pub(super) fn ide_names_beyond(
        &self,
        failed: (Span, Option<ProcId>),
        names: &[String],
    ) -> bool {
        let (span, id) = failed;

        // Most bodies do not name any of them: the text says so before the lookups are read.
        if !self.ide_mentions(span, names) {
            return false;
        }

        let looked: Vec<String> = match (id, self.ed.facts()) {
            (Some(id), Some(facts)) => facts
                .lookups
                .of(Owner::Body(id))
                .into_iter()
                .map(|(_, name)| name.as_str().to_string())
                .collect(),
            _ => Vec::new(),
        };
        let names: Vec<String> = names
            .iter()
            .filter(|name| !looked.contains(name))
            .cloned()
            .collect();

        self.ide_mentions(span, &names)
    }

    /// Whether the text at `span` has one of `names` as a word.
    pub(super) fn ide_mentions(&self, span: Span, names: &[String]) -> bool {
        if span.file.0 as usize >= self.src.sources.len() {
            return true;
        }

        let text = self.src.sources.snippet(span);

        // A name that is not in the text at all is not a word of it: searching is cheaper than
        // splitting a text into words.
        let near: Vec<&String> = names.iter().filter(|n| text.contains(n.as_str())).collect();

        !near.is_empty()
            && text
                .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                .any(|word| near.iter().any(|n| n.as_str() == word))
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
