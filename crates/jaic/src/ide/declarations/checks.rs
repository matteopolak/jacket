//! What an edit of declarations checks before it changes the compile: the declarations that
//! come, the names it touches, and the bodies that failed.
use std::sync::Arc;

use super::{DeclarationEdit, DeclarationRefused};
use crate::ast;
use crate::fxhash::HashSet;
use crate::ide::Owner;
use crate::sema::Compiler;
use crate::sema::procs::BodyState;
use crate::sema::scope::{EntityId, EntityKind, EntityState, Resolved};
use crate::sema::value::ProcId;
use crate::source::{FileId, Span};

impl Compiler {
    /// Whether entity `id` is a macro (`#expand`) or an alias of one.
    pub(super) fn ide_makes_a_macro(&self, id: EntityId) -> bool {
        matches!(
            &self.entity(id).state,
            EntityState::Done(Resolved::Proc(p)) if self.proc(*p).is_macro
        )
    }

    /// Whether the declaration at `span` of `file` can be taken out of the compile. Changes
    /// nothing.
    ///
    /// ```ignore
    /// self.ide_check_removal(file, span)?;
    /// ```
    pub(super) fn ide_check_removal(
        &self,
        file: FileId,
        span: Span,
    ) -> Result<(), DeclarationRefused> {
        let declared = self.ide_declared_by(file, span);

        if declared.is_empty() && !self.ide_is_shadowed(span) {
            Err(DeclarationRefused::NoSuchDeclaration)
        } else if self.ide_takes_a_clashing_name(&declared, span) {
            Err(DeclarationRefused::Duplicate)
        } else if self.ide_ran_within(span) {
            Err(DeclarationRefused::RanAtCompileTime)
        } else if declared.iter().any(|&id| self.ide_makes_a_macro(id)) {
            Err(DeclarationRefused::Macro)
        } else {
            Ok(())
        }
    }

    /// Whether one of `declared`, or the shadowed declaration at `span`, has a name that two
    /// procedures clash under.
    fn ide_takes_a_clashing_name(&self, declared: &[EntityId], span: Span) -> bool {
        declared
            .iter()
            .any(|&id| self.ide_is_clashing(self.entity(id).name))
            || self
                .ide_shadowed_decls(&[span])
                .iter()
                .any(|d| d.names.iter().any(|n| self.ide_is_clashing(n.name)))
    }

    /// Whether procedures named `name` cannot be told apart somewhere.
    pub(super) fn ide_is_clashing(&self, name: crate::intern::Sym) -> bool {
        self.ed
            .facts()
            .is_some_and(|facts| facts.clashing.contains(&name))
    }

    /// Whether compile-time code could have run a procedure written inside `span`, or a
    /// `#modify` block ran for a call written there: what the block recorded (the names it
    /// assigns are declared at the call) is made again by running it, which a finished compile
    /// does not do.
    pub(super) fn ide_ran_within(&self, span: Span) -> bool {
        self.pr.ids().any(|id| {
            let proc = self.proc(id);
            let p = proc.span;
            let at = proc.instantiated_at;

            (p.file == span.file
                && span.start <= p.start
                && p.end <= span.end
                && self.ide_ran_at_compile_time(id))
                || (proc.bindings.is_some()
                    && !proc.lit.header.modify.is_empty()
                    && at.file == span.file
                    && span.start <= at.start
                    && at.end <= span.end)
        })
    }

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

    /// Whether one of `ids`, the holders of a name, stays and cannot be settled against a new
    /// declaration of it: only a `single` one is settled, and only against declarations.
    fn ide_stays_taken(&self, ids: &[EntityId], found: &[EntityId], single: bool) -> bool {
        ids.iter()
            .filter(|id| !found.contains(id))
            .any(|&id| !single || !matches!(self.entity(id).kind, EntityKind::Decl { .. }))
    }

    /// Whether the declarations `stmts` that come in place of the entities `found` are ones an
    /// edit in place can make: names, operators, types, polymorphic procedures and `main` are
    /// what a check of the whole program decides the order or the reach of. `text` is what
    /// `stmts` were read from, which the compile does not have yet.
    pub(super) fn ide_check_arrivals(
        &self,
        origin: FileId,
        found: &[EntityId],
        shadowed: &[Arc<ast::Decl>],
        stmts: &[ast::Stmt],
        text: &str,
    ) -> Result<(), DeclarationRefused> {
        if self
            .ed
            .facts()
            .is_some_and(|facts| facts.untracked_duplicates)
        {
            return Err(DeclarationRefused::Duplicate);
        }

        // A name taken twice is settled by the edit, between declarations of one name each.
        if let Some(scopes) = self.ide_declaring_scopes(origin) {
            let mut seen: HashSet<crate::intern::Sym> = HashSet::default();

            for stmt in stmts {
                let ast::StmtKind::Decl(d) = &stmt.kind else {
                    continue;
                };

                for name in &d.names {
                    if self.ide_is_clashing(name.name) {
                        return Err(DeclarationRefused::Duplicate);
                    }

                    let again = !seen.insert(name.name);
                    // What a `using` declaration or a list of names takes is not settled.
                    let single = d.names.len() == 1 && !d.using;
                    let taken = scopes.iter().any(|&scope| {
                        self.scope_names(scope, name.name)
                            .is_some_and(|ids| self.ide_stays_taken(ids, found, single))
                    });

                    if taken || (again && !single) {
                        return Err(DeclarationRefused::Duplicate);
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

        let decl_of = |id: EntityId| match &self.entity(id).kind {
            EntityKind::Decl {
                decl, ..
            } => Some(decl.clone()),
            _ => None,
        };
        let old_decls: Vec<_> = found
            .iter()
            .filter_map(|&id| decl_of(id))
            .chain(shadowed.iter().cloned())
            .collect();

        if old_decls.iter().any(|d| operator(d))
            || stmts
                .iter()
                .any(|stmt| matches!(&stmt.kind, ast::StmtKind::Decl(d) if operator(d)))
        {
            return Err(DeclarationRefused::Operator);
        }

        // `using` declares names beside its own, which replacing the declaration would leave
        // behind.
        if found
            .iter()
            .any(|&id| matches!(&self.entity(id).kind, EntityKind::Decl { decl, .. } if decl.using))
            || stmts
                .iter()
                .any(|stmt| matches!(&stmt.kind, ast::StmtKind::Decl(d) if d.using))
        {
            return Err(DeclarationRefused::NotADeclaration);
        }

        // A type does not become something else, and a polymorphic procedure does not come or go
        // alone (one replaced by another does): the instances and the records of the types they
        // are made from are kept by whoever made them first.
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
        let had_main = old_decls
            .iter()
            .any(|d| d.names.iter().any(|n| is_main(n.name.as_str())));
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
        let header = |decl: &ast::Decl| match decl.value.get_parsed().map(|v| &v.kind) {
            Some(ast::ExprKind::Proc(lit)) => Some(lit.header.span),
            _ => None,
        };
        let main_header = |decls: Vec<&ast::Decl>| {
            decls
                .into_iter()
                .find(|d| d.names.iter().any(|n| is_main(n.name.as_str())))
                .and_then(header)
        };
        let words = |header: &str| header.split_whitespace().collect::<Vec<_>>().join(" ");
        let old_main = main_header(old_decls.iter().map(|d| &**d).collect())
            .map(|at| words(self.src.sources.snippet(at)));
        let new_main = main_header(new_decls.clone())
            .map(|at| words(&text[at.start as usize..at.end as usize]));

        if had_main != has_main || !main_is_proc || old_main != new_main {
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
                for decl in self.ide_shadowed_decls(&[span]) {
                    for name in &decl.names {
                        gone.push((
                            name.name.as_str().to_string(),
                            self.src.sources.snippet(span).to_string(),
                        ));
                    }
                }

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

    /// Brings the index of the bodies that failed (`FailedIndex`) up to date: made whole the
    /// first time, then only for the procedures made since, those checked again (`failed_dirty`)
    /// and those taken away.
    pub(super) fn ide_failed_sync(&mut self) {
        let total = self.pr.procs.len();
        let Some(facts) = self.ed.facts_mut() else {
            return;
        };
        let mut index = facts.failed_index.take();
        let mut todo: Vec<ProcId> = std::mem::take(&mut facts.failed_dirty)
            .into_iter()
            .collect();

        match &index {
            None => todo = (0..total as u32).map(ProcId).collect(),
            Some(index) => {
                todo.extend((index.seen..total as u32).map(ProcId));
                todo.extend(
                    index
                        .bodies
                        .keys()
                        .filter(|&&id| self.ide_gone(id))
                        .copied(),
                );
            }
        }

        let index = index.get_or_insert_with(FailedIndex::default);

        index.seen = total as u32;

        for id in todo {
            index.remove(id);

            if (id.0 as usize) < total
                && !self.ide_gone(id)
                && let Some((whole, header, lenient)) = self.ide_failed_state(id)
            {
                let text = self.src.sources.snippet(whole);
                let header = self.src.sources.snippet(header);

                index.insert(id, lenient, text, header);
            }
        }

        if let Some(facts) = self.ed.facts_mut() {
            facts.failed_index = Some(std::mem::take(index));
        }
    }

    /// Whether the body of `id` failed in a file the editor checks whole, and where its text is
    /// (the whole procedure) and whether it failed partway (else its signature failed and it was
    /// not checked at all).
    fn ide_failed_state(&mut self, id: ProcId) -> Option<(Span, Span, bool)> {
        let p = self.proc(id);

        if p.is_poly || p.is_macro || p.bindings.is_some() || !p.lit.has_body() {
            return None;
        }

        let end = p.lit.body_span().map_or(p.span.end, |b| b.end);
        let whole = Span {
            end: end.max(p.span.end),
            ..p.span
        };
        let lenient = self.pr.lenient_failures.contains_key(&id);
        let header = p.lit.header.span;
        let broken = match p.body_state {
            BodyState::Queued => lenient,
            BodyState::NotNeeded => self.signature(id, self.proc(id).span).is_err(),
            _ => false,
        };

        (broken && self.ide_wants(whole.file)).then_some((whole, header, lenient))
    }

    /// The bodies of the index that mention one of `names`.
    pub(super) fn ide_failed_mentioning(&self, names: &[String]) -> Vec<ProcId> {
        let Some(index) = self.ed.facts().and_then(|f| f.failed_index.as_ref()) else {
            return Vec::new();
        };
        let mut found: Vec<ProcId> = names
            .iter()
            .filter_map(|name| index.words.get(name.as_str()))
            .flatten()
            .copied()
            .collect();

        found.sort_by_key(|id| id.0);
        found.dedup();
        found
    }

    /// Whether the failed body `id` failed partway (else in its signature).
    pub(super) fn ide_failed_partway(&self, id: ProcId) -> bool {
        self.ed
            .facts()
            .and_then(|f| f.failed_index.as_ref())
            .and_then(|ix| ix.bodies.get(&id))
            .is_some_and(|body| body.lenient)
    }

    /// Notes that whether the body of `id` failed may have changed since the index of the
    /// failed bodies was brought up to date.
    pub(crate) fn ide_failure_changed(&mut self, id: ProcId) {
        if let Some(facts) = self.ed.facts_mut()
            && facts.failed_index.is_some()
        {
            facts.failed_dirty.insert(id);
        }
    }

    /// The edits that make again, from their declarations, the procedures whose signature did not
    /// resolve and whose header names one of the `touched` names, with the names they declare: what is made
    /// again resolves the signature now, or not. `proc_of` is the entity that made each
    /// procedure, made when first wanted.
    pub(super) fn ide_failed_signature_redos(
        &self,
        touched: &[(crate::sema::ScopeId, crate::intern::Sym)],
        proc_of: &mut Option<crate::fxhash::HashMap<ProcId, EntityId>>,
        redone: &mut HashSet<Span>,
    ) -> Result<Vec<(DeclarationEdit, String)>, DeclarationRefused> {
        let names: Vec<String> = touched
            .iter()
            .map(|(_, name)| name.as_str().to_string())
            .collect();
        let names = &names[..];
        let mut redos = Vec::new();

        for id in self.ide_failed_mentioning(names) {
            if self.ide_gone(id)
                || self.ide_failed_partway(id)
                || !self.ide_failed_names_beyond(id, names)
            {
                continue;
            }

            let made = proc_of
                .get_or_insert_with(|| self.ide_procs_made())
                .get(&id)
                .copied();
            let Some(entity) = made else {
                return Err(DeclarationRefused::FailedBodies);
            };

            if let EntityKind::Decl {
                decl, ..
            } = &self.entity(entity).kind
                && redone.contains(&decl.span)
            {
                continue;
            }

            let Some(redo) = self.ide_redo_edit(entity, redone) else {
                return Err(DeclarationRefused::FailedBodies);
            };

            redos.push((redo, self.entity(entity).name.as_str().to_string()));
        }

        Ok(redos)
    }

    /// Whether the failed body `id` (see `ide_failed_sync`) names one of `names`, other than by
    /// a lookup it made before it failed: the edit finds those lookups, and not the rest. A body
    /// whose signature failed looked nothing up.
    pub(super) fn ide_failed_names_beyond(&self, id: ProcId, names: &[String]) -> bool {
        let Some(facts) = self.ed.facts() else {
            return true;
        };
        let Some(body) = facts
            .failed_index
            .as_ref()
            .and_then(|ix| ix.bodies.get(&id))
        else {
            return false;
        };
        // A body that was not checked because its signature failed looked nothing up: only the
        // names its header holds can change what the signature says.
        let words = if body.lenient {
            &body.words
        } else {
            &body.header
        };
        let near: Vec<&String> = names
            .iter()
            .filter(|name| words.contains(name.as_str()))
            .collect();

        if near.is_empty() {
            return false;
        }

        if !body.lenient {
            return true;
        }

        let looked: Vec<String> = facts
            .lookups
            .of(Owner::Body(id))
            .into_iter()
            .map(|(_, name)| name.as_str().to_string())
            .collect();

        near.iter().any(|name| !looked.contains(name))
    }
}

/// The bodies that failed, in the files the editor checks whole, by the words their text holds:
/// what an edit that declares or takes away names looks up to find those it must not leave be.
/// Kept up to date as bodies are checked again, not made again for each edit.
#[derive(Default)]
pub(crate) struct FailedIndex {
    /// The procedures there were when it was last brought up to date.
    seen: u32,
    bodies: crate::fxhash::HashMap<ProcId, FailedBody>,
    words: crate::fxhash::HashMap<Box<str>, Vec<ProcId>>,
}

struct FailedBody {
    /// It failed partway (its lookups before the failure are recorded), not in its signature.
    lenient: bool,
    /// The words of the procedure's header, where a signature that failed names what it needed.
    header: HashSet<Box<str>>,
    /// The words of the whole procedure.
    words: HashSet<Box<str>>,
}

impl FailedIndex {
    fn insert(&mut self, id: ProcId, lenient: bool, text: &str, header: &str) {
        let words_of = |text: &str| -> HashSet<Box<str>> {
            text.split(|c: char| !(c.is_alphanumeric() || c == '_'))
                .filter(|w| !w.is_empty())
                .map(Box::from)
                .collect()
        };
        let words = words_of(text);

        for word in &words {
            self.words.entry(word.clone()).or_default().push(id);
        }

        self.bodies.insert(
            id,
            FailedBody {
                lenient,
                header: words_of(header),
                words,
            },
        );
    }

    fn remove(&mut self, id: ProcId) {
        if let Some(body) = self.bodies.remove(&id) {
            for word in &body.words {
                if let Some(ids) = self.words.get_mut(word) {
                    ids.retain(|&i| i != id);
                }
            }
        }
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

/// Whether `decl` declares a struct, union or enum. A value a cached module left for later is
/// parsed to tell.
pub(super) fn declares_type(decl: &ast::Decl) -> bool {
    matches!(
        decl.value.get().map(|v| &v.kind),
        Some(ast::ExprKind::Struct(_) | ast::ExprKind::Enum(_))
    )
}

/// Whether `decl` is a procedure (not a macro) or a constant or variable that is not a type: its
/// name is all it adds to what a name's help reads.
pub(super) fn plain_declaration(decl: &ast::Decl) -> bool {
    match decl.value.get().map(|v| &v.kind) {
        Some(ast::ExprKind::Proc(lit)) => !lit.header.flags.expand(),
        Some(ast::ExprKind::Struct(_) | ast::ExprKind::Enum(_)) => false,
        _ => true,
    }
}
