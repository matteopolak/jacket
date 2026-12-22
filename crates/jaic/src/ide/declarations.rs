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
mod after;
mod checks;
mod dropped;
mod duplicates;
mod lookups;
mod recovered;
mod structs;
use std::sync::Arc;

pub(crate) use checks::FailedIndex;
use checks::plain_declaration;
pub(crate) use duplicates::Shadowed;

use crate::ast;
use crate::diagnostics::{Code, Diagnostic};
use crate::fxhash::{HashMap, HashSet};
use crate::ide::Owner;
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
    /// The declaration that comes takes the place of the one the edit before it in the same
    /// call took away, as the several declarations written where one stood do.
    pub shares_place: bool,
    /// The declaration that comes stands after this one, which stays: it takes the place that
    /// follows it in the file's order (when nothing goes, as for a declaration pasted between
    /// two).
    pub after: Option<Span>,
}

/// Why an edit could not be made in place; the caller checks the whole program instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeclarationRefused {
    /// The compile records no editor facts, or the file is not one of its files.
    NotRecorded,
    /// The statement to add is not a declaration (an `#import`, `#if`, `#run`, ... changes more
    /// than names), or the one to remove is inside one (an `#if` arm).
    NotADeclaration,
    /// No declaration of the file is at the span to remove.
    NoSuchDeclaration,
    /// The text that comes, or the file, has a syntax error whose recovery is not confined to
    /// the declarations that are replaced (an unclosed brace or string, say), or holds a
    /// construct that is read leniently: a check of the whole program says what is wrong.
    Syntax,
    /// The syntax tree of the file is shared with another compile, so it cannot take the new
    /// declaration in place of the old.
    SharedTree,
    /// Checking again what the edit touched asked for compile-time code to run, which a finished
    /// compile cannot do: the compile has taken in part of the edit and answers for neither text.
    NeedsCompileTime,
    /// Compile-time code of the compile could have run a procedure the edit takes away or
    /// replaces, so what it did came from the old text. Nothing changed.
    RanAtCompileTime,
    /// As `RanAtCompileTime`, for a body the edit checks again or a declaration it makes again,
    /// found once the edit was under way: the compile has changed and answers for neither text.
    DependentRanAtCompileTime,
    /// A procedure the edit declares has a signature that does not resolve (a parameter of a
    /// type that is not there). What a check of the whole program leaves of such a procedure
    /// (its hover, the colors of its body) is not what an edit in place leaves. The compile has
    /// changed.
    Unresolved,
    /// A name is taken twice by something other than two declarations of one name each (an
    /// `#import`'s name, `a, b :: ...`, a declaration of a file the editor does not have open):
    /// which of the two a check of the whole program leaves in the scope is not worked out here.
    /// Or two procedures of a name have identical parameter types.
    Duplicate,
    /// A metaprogram that built the compile reads what the declarations the edit takes away or
    /// makes hold (their kind is among what it asks its messages for): what it did came from the
    /// old text.
    ReadByMetaprogram,
    /// An operator overload comes or goes. Operators are looked up by the types of their
    /// operands, not by a name, so the bodies that use one are not recorded as looking up its
    /// name.
    Operator,
    /// The edit makes `main`, the entry point, come, go or be something other than a procedure:
    /// what only the old one reached would stay checked, and what only the new one reaches would
    /// not be.
    EntryPoint,
    /// A procedure of a file the editor checks whole has a signature that did not resolve, and
    /// its header names a name the edit changes, but the declaration that made it cannot be made
    /// again (it is not written in a file of the compile). The compile may have changed.
    FailedBodies,
    /// The declaration that comes runs compile-time code or loads source: a fresh check of the
    /// program is the one that does that.
    RunsCode,
    /// A type (a struct, a union, an enum) or a polymorphic procedure is what goes or what comes:
    /// what a check made from it (the instances, what `#modify` returned) is keyed by a type or
    /// a procedure that is new, and making that again asks compile-time code to run.
    Type,
    /// A macro (`#expand`) is what goes: its expansions in other bodies hold spans of its text.
    Macro,
    /// What a check made once as the program loaded read (a static `#if`, an `#import`'s
    /// arguments, a `using`, a top-level `#run`, the types of the `Context`'s `#add_context`
    /// members) is a name the edit made again: that check is not made again by an edit, so its
    /// facts would name the declaration that went. The compile has changed.
    ReadByDirective,
}

impl DeclarationRefused {
    /// Whether the compile was changed before the edit was refused, so it can no longer be kept.
    pub fn changed_compile(self) -> bool {
        matches!(
            self,
            Self::NeedsCompileTime
                | Self::DependentRanAtCompileTime
                | Self::Unresolved
                | Self::FailedBodies
                | Self::ReadByDirective
        )
    }
}

/// Where what a declaration brings is noted.
struct Arrived<'a> {
    touched: &'a mut Vec<(ScopeId, Sym)>,
    made: &'a mut Vec<EntityId>,
    errors: &'a mut Vec<Diagnostic>,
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
    /// Where each of those bodies is (its whole procedure), and each declaration that went or was
    /// made again, for a caller that keeps the errors of a compile to drop what lies in them:
    /// they were checked again and `errors` is what is left.
    pub spans: Vec<Span>,
    /// The declarations made again because what they were made from changed (a type, a
    /// procedure their signature or value read).
    pub redeclared: usize,
    /// What a call that replaced declarations took in the end: the block of the compile (its
    /// file or segment) and the range of the text now, narrower than the one asked for when the
    /// declarations at its ends stayed as they were.
    pub placed: Option<(Span, std::ops::Range<usize>)>,
    /// The names the edit declared or took away.
    pub names: Vec<String>,
    /// Every one of them is a procedure or a constant that is not a type, and nothing was made
    /// again: what is worked out from names beyond these (an enum's members, the namespaces a
    /// module exports) is as it was.
    pub plain: bool,
}

impl Compiler {
    /// Notes that the body being checked looks `name` up from `scope`.
    #[inline]
    pub(crate) fn ide_note_lookup(&mut self, scope: ScopeId, name: Sym) {
        if let Some(facts) = self.ed.facts_mut()
            && !matches!(facts.owner, Owner::Top | Owner::Audit)
        {
            let owner = facts.owner;

            facts.lookups.insert(owner, (scope, name));
        }
    }

    /// What the editor asked of the calls of bodies nothing checked read the old declarations:
    /// it asks again.
    fn ide_ask_again(&mut self, asked: &[Owner]) {
        if let Some(facts) = self.ed.facts_mut() {
            for &owner in asked {
                facts.retract(owner);
            }
        }
    }

    /// The scopes a file's top-level declarations are in: its own and its module's.
    pub(in crate::ide) fn ide_declaring_scopes(&self, file: FileId) -> Option<[ScopeId; 2]> {
        let info = self.src.files.iter().find(|f| f.id == file)?;

        Some([info.scope, self.ns.modules[info.module.0 as usize].scope])
    }

    /// Whether compile-time code ran in this compile (a `#run`, a `#assert`, a metaprogram): what
    /// it read, it read from the files of the compile or the editor's open texts.
    pub fn ide_ran_compile_time_code(&self) -> bool {
        self.ct.executions > 0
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
        self.ide_check_edits(edits)?;

        // A body in a file the editor checks whole that failed partway: the names it would have
        // looked up after the failure are not recorded. It is read as text: one that names a name
        // the edit touches, other than by a lookup it made before it failed, is checked again
        // with the bodies that looked the name up. A procedure whose signature failed looked
        // nothing up: one whose header names a name the edit touches is made again from its
        // declaration, below.
        let (changed_names, all_names) = self.ide_names_touched(edits);

        self.ide_failed_sync();

        let mut failed_bodies: Vec<ProcId> = Vec::new();

        for id in self.ide_failed_mentioning(&all_names) {
            if self.ide_failed_partway(id) && self.ide_failed_names_beyond(id, &changed_names) {
                failed_bodies.push(id);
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

        // The errors of what the edits take away, which the compile no longer has.
        let mut gone_errors: Vec<Diagnostic> = Vec::new();
        // Where those were, which a caller that keeps the errors drops what lies in.
        let mut gone_spans: Vec<Span> = Vec::new();
        let mut redone_names: Vec<String> = Vec::new();
        // What the procedures that go used, which a check of the new text may not reach.
        let mut dropped_uses: Vec<ProcId> = Vec::new();
        // The errors of names taken twice, as they stand now, and the ones they had.
        let mut out_errors = duplicates::Settled::default();
        let mut shared_order = None;
        let mut redeclared = 0;
        // What the edits take away, so that an entity that looked a name up is made again once.
        let mut redone: HashSet<Span> = edits.iter().filter_map(|e| e.removed).collect();
        let mut reach: HashMap<ScopeId, HashSet<ScopeId>> = HashMap::default();
        let mut edits = edits.to_vec();
        let mut at = 0;
        let mut discovered = 0;

        while at < edits.len() {
            let edit = edits[at].clone();

            at += 1;

            let [file_scope, module_scope] = self
                .ide_declaring_scopes(edit.file)
                .ok_or(DeclarationRefused::NotRecorded)?;
            let mut order = edit.shares_place.then_some(shared_order).flatten();

            if let Some(after) = edit.after
                && let Some(id) = self.ide_declared_by(edit.file, after).first()
            {
                order = Some(self.entity(*id).order);
                shared_order = order;
            }

            if let Some(span) = edit.removed {
                let bound = self.ide_declared_by(edit.file, span);

                // A declaration has an entity or is shadowed. One that has an entity and is
                // kept as shadowed is leaving its scope for the latter.
                if bound.is_empty() {
                    for gone in self.ide_take_shadowed(span) {
                        order = Some(gone.order);
                        touched.push((gone.scope, gone.name));
                        gone_errors.extend(gone.error);
                    }
                }

                for id in bound {
                    if self.ide_makes_a_macro(id) {
                        return Err(DeclarationRefused::NeedsCompileTime);
                    }

                    if self.ide_ran_within(span) {
                        return Err(DeclarationRefused::DependentRanAtCompileTime);
                    }

                    let e = self.entity(id);
                    let (scope, name) = (e.scope, e.name);

                    order = Some(e.order);
                    self.ide_forget_entity(id, &mut gone_errors, &mut dropped_uses);
                    self.unbind_name(scope, name, id);
                    touched.push((scope, name));
                }

                self.ide_forget_procs_within(span, &mut gone_errors, &mut dropped_uses);
                gone_spans.push(span);

                let inside = self.ide_structs_within(span);

                if let Some(facts) = self.ed.facts_mut() {
                    facts.forget_within(span);

                    for s in inside {
                        facts.retract(Owner::Layout(s));
                    }
                }

                shared_order = order;
            }

            if let Some((stmt, vis)) = &edit.added {
                self.ide_add_declaration(
                    (stmt, *vis),
                    order,
                    [file_scope, module_scope],
                    &mut Arrived {
                        touched: &mut touched,
                        made: &mut made,
                        errors: &mut declare_errors,
                    },
                );
            }

            // What was resolved from a name that changed is made again: the declarations that
            // read it (a type is what a signature or a field was made from), the signatures
            // and the layouts, then what read those.
            // Asked once for all the names a round touched, which is one scan of the lookups.
            if at < edits.len() {
                continue;
            }

            // Which declaration of a name taken twice is in the scope is that of the one
            // written first: taking it out or declaring another is an edit of its own.
            let settled = self.ide_settle_names(&touched[discovered..], &mut out_errors)?;

            if !settled.is_empty() {
                edits.extend(settled);
                continue;
            }

            let fresh = touched[discovered..].to_vec();

            discovered = touched.len();
            let mut proc_of: Option<HashMap<ProcId, EntityId>> = None;
            let mut struct_of: Option<HashMap<crate::types::StructId, EntityId>> = None;

            let mut asked = Vec::new();

            for owner in self.ide_owners_to_redo(&fresh, &mut reach)? {
                let id = match owner {
                    Owner::Callees(_) => {
                        asked.push(owner);
                        None
                    }
                    Owner::Entity(id) => Some(id),
                    Owner::Signature(p) | Owner::Sketch(p) | Owner::Probe(p) => {
                        let p = self.proc(p).generic.unwrap_or(p);

                        proc_of
                            .get_or_insert_with(|| self.ide_procs_made())
                            .get(&p)
                            .copied()
                    }
                    Owner::Layout(s) => {
                        let made = struct_of.get_or_insert_with(|| self.ide_structs_made());

                        self.ide_struct_declared_by(s, made)
                    }
                    Owner::PolyStruct(_) => return Err(DeclarationRefused::Type),
                    _ => None,
                };

                if let Some(id) = id
                    && let Some(redo) = self.ide_redo_edit(id, &mut redone)
                {
                    redone_names.push(self.entity(id).name.as_str().to_string());
                    edits.push(redo);
                    redeclared += 1;
                }
            }

            // A procedure whose signature did not resolve looked nothing up: the names its
            // header holds are all that can change what the signature says.
            for (redo, name) in
                self.ide_failed_signature_redos(&fresh, &mut proc_of, &mut redone)?
            {
                redone_names.push(name);
                edits.push(redo);
                redeclared += 1;
            }

            self.ide_ask_again(&asked);
        }

        // What was made again may be named in a body that failed partway: it is checked again,
        // as above. (A procedure whose signature failed was made again with the names it holds.)
        for id in self.ide_failed_mentioning(&redone_names) {
            if !self.ide_gone(id)
                && self.ide_failed_partway(id)
                && self.ide_failed_names_beyond(id, &redone_names)
            {
                failed_bodies.push(id);
            }
        }

        let mut out = DeclarationsEdited {
            redeclared,
            ..DeclarationsEdited::default()
        };
        let mut seen = HashSet::default();

        let mut looking = self.ide_bodies_looking_up_any(&touched);

        looking.extend(failed_bodies);

        for body in looking {
            if seen.insert(body) && self.body_was_checked(body) {
                out.bodies.push(body);
            }
        }

        // A body compile-time code ran was read from the old text.
        if out
            .bodies
            .iter()
            .any(|&id| self.ide_ran_at_compile_time(id))
        {
            return Err(DeclarationRefused::DependentRanAtCompileTime);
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
        out.taken_back.extend(gone_errors);
        out.errors.extend(declare_errors);
        out.errors
            .extend(out_errors.errors.into_iter().map(|(_, error)| error));
        out.taken_back.extend(out_errors.taken_back);
        out.errors
            .extend(self.ide_audit_declared(&made, procs_before));

        // A polymorphic procedure the edit's checks instantiated is no longer one nothing calls:
        // its sketch, made while nothing did, is taken back.
        let instantiated: Vec<ProcId> = self.pr.ids_from(procs_before).collect();

        self.ide_unsketch(&instantiated);

        // A procedure whose signature does not resolve has a body that is checked only as far
        // as the names allow, which a check of the whole program decides from where it stood.
        let mut unresolved: Vec<(ProcId, Span)> = Vec::new();

        for i in procs_before..self.pr.procs.len() {
            let id = ProcId(i as u32);
            let p = self.proc(id);
            let (plain, span) = (!p.is_poly && !p.is_macro && p.lit.has_body(), p.span);

            if plain {
                unresolved.push((id, span));
            }
        }

        if unresolved
            .into_iter()
            .any(|(id, span)| self.signature(id, span).is_err())
        {
            return Err(DeclarationRefused::Unresolved);
        }

        // A check of the whole program that meets two procedures of a name it cannot tell
        // apart records less of what follows than checking the bodies again here does.
        let clashes = |e: &Diagnostic| e.code == Code::ProcTwoProceduresName;

        if out.errors.iter().any(clashes) || self.check_declared_overloads().is_err() {
            return Err(DeclarationRefused::Duplicate);
        }

        // What the lints read of the library is lowered next (`lower_deferred_bodies`); doing it
        // here shows whether it asks compile-time code to run, which a finished compile cannot.
        self.lower_deferred_bodies();

        // A polymorphic procedure no call instantiated is sketched, as it is in a whole check.
        let made_polymorphs = (procs_before..self.pr.procs.len())
            .any(|i| self.proc(ProcId(i as u32)).is_poly || self.proc(ProcId(i as u32)).is_macro);

        if made_polymorphs
            && self
                .ed
                .facts()
                .is_some_and(|facts| !facts.sketch_runs.is_empty())
        {
            self.ide_sketch_polymorphs_from(procs_before);
        }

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
        // The declarations that were made again (and those the edits take away) hold errors the
        // new ones make again if they still stand.
        out.spans.extend(gone_spans);
        // A failure remembered from a check that ran after the compile closed is the same thing:
        // it is what code that has to run reads like.

        if out
            .errors
            .iter()
            .any(|e| e.code == crate::diagnostics::Code::CompileClosed)
            || self.ct.interp.refused_calls() != refused_before
            || self
                .ed
                .facts()
                .is_some_and(|facts| facts.closed_calls != closed_before)
        {
            return Err(DeclarationRefused::NeedsCompileTime);
        }

        // What only the procedures that went used (an instance, a library body) is
        // not made by a check of the text.
        let dropped = self.ide_drop_unused(&dropped_uses);

        out.taken_back.extend(dropped);
        // A caller takes every declaration edit to reach beyond the declarations.
        let _ = self.ide_note_never_returns();

        Ok(out)
    }

    /// Why none of `edits` can be applied, if so.
    fn ide_check_edits(&self, edits: &[DeclarationEdit]) -> Result<(), DeclarationRefused> {
        for edit in edits {
            self.ide_declaring_scopes(edit.file)
                .ok_or(DeclarationRefused::NotRecorded)?;

            if let Some((stmt, _)) = &edit.added
                && !matches!(stmt.kind, ast::StmtKind::Decl(_))
            {
                return Err(DeclarationRefused::NotADeclaration);
            }

            if let Some(span) = edit.removed {
                self.ide_check_removal(edit.file, span)?;
            }
        }

        if self
            .ed
            .facts()
            .is_some_and(|facts| facts.untracked_duplicates)
        {
            return Err(DeclarationRefused::Duplicate);
        }

        Ok(())
    }

    /// Declares `stmt`, which comes to the program at `order`, or takes a place after every
    /// statement. A declaration that was shadowed keeps its place.
    fn ide_add_declaration(
        &mut self,
        (stmt, vis): (&Arc<ast::Stmt>, ast::ScopeKind),
        order: Option<u32>,
        [file_scope, module_scope]: [ScopeId; 2],
        arrived: &mut Arrived<'_>,
    ) {
        let kept = match &stmt.kind {
            ast::StmtKind::Decl(d) => self.ide_take_shadowed(d.span).first().map(|s| s.order),
            _ => None,
        };
        let order = kept
            .or(order)
            .unwrap_or_else(|| self.statement_order(module_scope, 0));
        let before = self.ns.entities.len();
        let shadowed = self.ide_shadowed_count();

        // A declaration that fails to declare is the check's error to report, as it is for a
        // file that loads. A name taken twice is settled with the other declarations of the name.
        let declared = self.in_statement(order, module_scope, file_scope, |c| {
            c.declare_stmt(module_scope, file_scope, stmt, vis)
        });

        if let Err(error) = declared {
            if self.ide_shadowed_count() == shadowed {
                arrived.errors.push(*error);
            } else if let ast::StmtKind::Decl(d) = &stmt.kind {
                let name = d.names[0].name;

                arrived
                    .touched
                    .extend([(file_scope, name), (module_scope, name)]);
            }
        }

        for i in before..self.ns.entities.len() {
            let e = &self.ns.entities[i];

            arrived.touched.push((e.scope, e.name));
            arrived.made.push(EntityId(i as u32));
        }
    }

    /// Resolves what the edits declared and checks the bodies of the procedures they made, as the
    /// audit of a whole program does for what nothing reaches. Returns the errors found.
    fn ide_audit_declared(&mut self, made: &[EntityId], procs_before: usize) -> Vec<Diagnostic> {
        // What the program already had recorded is not this audit's to answer.
        let kept = self
            .ed
            .facts_mut()
            .map_or_else(Vec::new, |ide| ide.errors.take_all());
        let frame = self.ide_enter(Owner::Audit);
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
            let fresh = i >= procs_before;

            // `f: *Table` makes a procedure polymorphic, which is only known once the names
            // resolve: it is a procedure to check only when it is not.
            if fresh && wanted {
                let _ = self.refresh_implicit_poly(id);
            }

            let p = self.proc(id);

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

        // A procedure without a body (`#foreign`) has its parameters and library recorded from
        // its signature, as a check of the whole program does.
        self.ide_note_bodiless(procs_before);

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

        self.ide_leave(frame);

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
        let mut found: Option<Span> = self
            .ide_shadowed_spans()
            .find(|d| d.file == file && d.start < start && end < d.end);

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

    /// The top-level declarations of `file` that an edit of `start..end` takes in: the ones it
    /// reaches (touching an edge counts), or, between declarations, the one before it (the first
    /// one when none is before), which an edit that adds declarations there is made as the
    /// replacement of. In the order of the text, with the span from the start of the first to
    /// the end of the last. `None` when the file holds no declaration to take.
    pub fn ide_declarations_touching(
        &self,
        file: FileId,
        start: u32,
        end: u32,
    ) -> Option<(Vec<Span>, Span)> {
        let scopes = self.ide_declaring_scopes(self.ide_origin_file(file))?;
        let mut spans: Vec<Span> = self
            .ide_shadowed_spans()
            .filter(|d| d.file == file)
            .collect();

        for scope in scopes {
            for ids in self.scope_all_names(scope).values() {
                for &id in ids {
                    if let EntityKind::Decl {
                        decl, ..
                    } = &self.entity(id).kind
                        && decl.span.file == file
                        && !spans.contains(&decl.span)
                    {
                        spans.push(decl.span);
                    }
                }
            }
        }

        spans.sort_by_key(|s| s.start);

        let reached: Vec<Span> = spans
            .iter()
            .copied()
            .filter(|s| s.start <= end && start <= s.end)
            .collect();
        let taken = if reached.is_empty() {
            let before = spans.iter().rev().find(|s| s.end < start);

            vec![*before.or_else(|| spans.iter().find(|s| end < s.start))?]
        } else {
            reached
        };
        let hull = Span {
            file,
            start: taken.first()?.start,
            end: taken.last()?.end,
        };

        Some((taken, hull))
    }

    /// The entity whose declaration made each procedure (or polymorphic procedure): the one
    /// that writes it, not a name bound to it (`operator* :: #procedure_of_call scale(...)`
    /// stands for `scale` and has no declaration of it to make again).
    fn ide_procs_made(&self) -> HashMap<ProcId, EntityId> {
        let mut made: HashMap<ProcId, EntityId> = HashMap::default();
        let mut written: HashSet<ProcId> = HashSet::default();

        for i in 0..self.ns.entities.len() as u32 {
            let id = EntityId(i);

            let EntityState::Done(Resolved::Proc(p)) = &self.entity(id).state else {
                continue;
            };
            let at = self.proc(*p).span;
            let writes = matches!(
                &self.entity(id).kind,
                EntityKind::Decl { decl, .. }
                    if decl.span.file == at.file
                        && decl.span.start <= at.start
                        && at.end <= decl.span.end
            );

            if writes {
                written.insert(*p);
                made.insert(*p, id);
            } else if !written.contains(p) {
                made.insert(*p, id);
            }
        }

        made
    }

    /// The edit that makes entity `id` again from its own declaration, unless that was done, or
    /// the declaration is not one a tree holds.
    fn ide_redo_edit(&self, id: EntityId, redone: &mut HashSet<Span>) -> Option<DeclarationEdit> {
        let e = self.entity(id);
        let EntityKind::Decl {
            decl, ..
        } = &e.kind
        else {
            return None;
        };
        let span = decl.span;

        // A declaration the compile made for itself (a parameter baked into an instance) is
        // written in no file: the instance that holds it is made again, not it.
        self.src.sources.try_get(span.file)?;

        let origin = self.ide_origin_file(span.file);

        // One declared in a body (`p :: #procedure_of_call f(v)` inside a procedure) is made
        // again with the body, which can see the names it reads; at the top it would not.
        if !self.ide_declaring_scopes(origin)?.contains(&e.scope) || redone.contains(&span) {
            return None;
        }

        let stmt = self
            .ed
            .facts()?
            .trees
            .get(&origin)
            .and_then(|tree| {
                tree.file
                    .stmts
                    .iter()
                    .find(|s| matches!(&s.kind, ast::StmtKind::Decl(d) if d.span == span))
                    .cloned()
            })
            .unwrap_or_else(|| ast::Stmt {
                kind: ast::StmtKind::Decl(decl.clone()),
                span,
                notes: ast::Notes::default(),
            });
        let vis = if e.exported {
            ast::ScopeKind::Export
        } else if e.file_private {
            ast::ScopeKind::File
        } else {
            ast::ScopeKind::Module
        };

        redone.insert(span);

        Some(DeclarationEdit {
            file: origin,
            removed: Some(span),
            added: Some((Arc::new(stmt), vis)),
            shares_place: false,
            after: None,
        })
    }

    /// The file a segment was cut from, or `file` when it is not a segment.
    pub(in crate::ide) fn ide_origin_file(&self, file: FileId) -> FileId {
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
        self.ide_replace_declarations(&[removed], removed, text, range)
    }

    /// Replaces the neighbouring declarations at `removed` (`block`: from the start of the first
    /// to the end of the last) by the declarations written at `range` of `text`, none, one or
    /// several, which the compile reads as one segment. The new ones take the place of the first
    /// that goes. Nothing changes when the replacement is refused.
    pub fn ide_replace_declarations(
        &mut self,
        removed: &[Span],
        block: Span,
        text: &Arc<str>,
        range: std::ops::Range<usize>,
    ) -> Result<DeclarationsEdited, DeclarationRefused> {
        // What the edit leaves as it was (the declarations before and after the ones that
        // change) stays in the compile: only the rest is made again.
        let (removed, block, range, anchor) = self.ide_trim_unchanged(removed, block, text, range);

        self.ide_replace_trimmed(&removed, block, text, range, anchor)
    }

    fn ide_replace_trimmed(
        &mut self,
        removed: &[Span],
        block: Span,
        text: &Arc<str>,
        range: std::ops::Range<usize>,
        anchor: Option<Span>,
    ) -> Result<DeclarationsEdited, DeclarationRefused> {
        let origin = self.ide_origin_file(block.file);
        let mut found = Vec::new();

        for &span in removed {
            let ids = self.ide_declared_by(span.file, span);

            if ids.is_empty() && !self.ide_is_shadowed(span) {
                return Err(DeclarationRefused::NoSuchDeclaration);
            }

            found.extend(ids);
        }

        let inside = |s: Span| s.file == block.file && block.start <= s.start && s.end <= block.end;

        if self.ed.facts().is_none() || (removed.is_empty() && anchor.is_none()) {
            return Err(DeclarationRefused::NoSuchDeclaration);
        }

        // The file's tree holds the old declarations until they are swapped for the new ones.
        if let Some(tree) = self
            .ed
            .facts_mut()
            .and_then(|facts| facts.trees.get_mut(&origin))
            && Arc::get_mut(tree).is_none()
        {
            return Err(DeclarationRefused::SharedTree);
        }

        // A declaration that goes must be a statement of the file itself: one inside an `#if`
        // (or any other statement) is held by that statement's tree, which the edit does not
        // change.
        if self
            .ed
            .facts()
            .and_then(|facts| facts.trees.get(&origin))
            .is_some_and(|tree| {
                removed.iter().any(|span| {
                    span.file == origin
                        && !tree.file.stmts.iter().any(
                            |stmt| matches!(&stmt.kind, ast::StmtKind::Decl(d) if d.span == *span),
                        )
                })
            })
        {
            return Err(DeclarationRefused::NotADeclaration);
        }

        // A statement of the block that is not one of the declarations that go (an `#import`, an
        // `#if`) has effects the edit would leave behind or lose: a check of the whole program.
        if self
            .ed
            .facts()
            .and_then(|facts| facts.trees.get(&origin))
            .is_some_and(|tree| {
                tree.file.stmts.iter().any(|stmt| {
                    inside(stmt.span)
                        && !matches!(stmt.kind, ast::StmtKind::Empty)
                        && !matches!(&stmt.kind, ast::StmtKind::Decl(d) if removed.contains(&d.span))
                })
            })
        {
            return Err(DeclarationRefused::NotADeclaration);
        }

        // The visibility the first that goes, or the one the new ones follow, has at its place.
        let at = removed
            .first()
            .copied()
            .or(anchor)
            .ok_or(DeclarationRefused::NoSuchDeclaration)?;
        let vis = self
            .ide_visibility_at(at)
            .ok_or(DeclarationRefused::NoSuchDeclaration)?;
        let shadowed = self.ide_shadowed_decls(removed);

        // What goes is checked before the compile takes the new text in: a refusal after that
        // is of a changed compile.
        for &span in removed {
            self.ide_check_removal(origin, span)?;
        }

        // The library bodies the lints ask for are lowered while the file is as the index holds it:
        // the segment below changes the files of its document, and lowering follows the index.
        self.lower_deferred_bodies();

        let (file, first_line, last_line) = self.block_lines(block);
        let path = self.src.sources.get(block.file).path.clone();
        let source = crate::source::SourceFile::segment(
            path,
            text.clone(),
            file,
            (first_line, last_line),
            range.start,
        );
        let segment = self.src.sources.add_file(source);
        let recovered::Arrivals {
            stmts,
            errors: syntax_errors,
        } = self.ide_read_arrivals(origin, block, segment, text, range.clone())?;
        let was_lenient = self
            .ed
            .facts()
            .and_then(|facts| facts.trees.get(&block.file))
            .is_some_and(|tree| tree.file.lenient.iter().any(|l| inside(l.span)));

        if was_lenient {
            return Err(DeclarationRefused::Syntax);
        }

        // Nothing comes in the place of nothing: unless it is text that does not parse.
        if (stmts.is_empty() && removed.is_empty() && syntax_errors.is_empty())
            || stmts
                .iter()
                .any(|stmt| !matches!(stmt.kind, ast::StmtKind::Decl(_)))
        {
            return Err(DeclarationRefused::NotADeclaration);
        }

        self.ide_check_arrivals(origin, &found, &shadowed, &stmts)?;

        if super::replace::declares_a_type_in_a_body(&stmts) {
            return Err(DeclarationRefused::Type);
        }

        if super::replace::runs_code(&stmts) {
            return Err(DeclarationRefused::RunsCode);
        }

        // What a polymorphic struct made (its instances, keyed by the arguments) is not made
        // again from the names it reads.
        let polymorphic_struct = |decl: &ast::Decl| {
            matches!(
                decl.value.get_parsed().map(|v| &v.kind),
                Some(ast::ExprKind::Struct(lit)) if !lit.params.is_empty()
            )
        };

        if stmts
            .iter()
            .any(|stmt| matches!(&stmt.kind, ast::StmtKind::Decl(d) if polymorphic_struct(d)))
            || found.iter().any(|&id| {
                matches!(&self.entity(id).kind, EntityKind::Decl { decl, .. } if polymorphic_struct(decl))
            })
            || shadowed.iter().any(|decl| polymorphic_struct(decl))
        {
            return Err(DeclarationRefused::Type);
        }

        let lines = text[range.clone()].matches('\n').count() as u32 + 1;

        self.src
            .sources
            .replace_lines(file, first_line, last_line, lines);
        self.diag
            .warnings
            .retain(|w| !(inside(w.span) || w.notes.iter().any(|(s, _)| inside(*s))));

        if let Some(facts) = self.ed.facts_mut() {
            facts.parse_errors.retain(|d| !inside(d.span));
            facts.parse_errors.extend(syntax_errors.iter().cloned());
            facts.forget_within(block);

            if let Some(tree) = facts.trees.get_mut(&origin).and_then(Arc::get_mut) {
                tree.diagnostics.retain(|d| !inside(d.span));
                tree.diagnostics.extend(syntax_errors.iter().cloned());

                // The tree reads as a fresh parse of the text now would: the new declarations
                // stand where the old ones did.
                let old = std::mem::take(&mut tree.file.stmts);

                for stmt in old {
                    let gone = removed
                        .iter()
                        .position(|r| matches!(&stmt.kind, ast::StmtKind::Decl(d) if d.span == *r));

                    let before = removed.is_empty()
                        && anchor.is_some_and(
                            |a| matches!(&stmt.kind, ast::StmtKind::Decl(d) if d.span == a),
                        );

                    match gone {
                        Some(0) => tree.file.stmts.extend(stmts.iter().cloned()),
                        Some(_) => {}
                        None => {
                            tree.file.stmts.push(stmt);

                            if before {
                                tree.file.stmts.extend(stmts.iter().cloned());
                            }
                        }
                    }
                }
            }
        }

        let edit_stmts: Vec<Arc<ast::Stmt>> = stmts.iter().cloned().map(Arc::new).collect();
        let mut news = stmts.into_iter().map(Arc::new);
        let mut edits = Vec::new();

        // The declarations after the first go before any comes: a new one may have the name of
        // an old one that is not where it stands (two swapped).
        for &span in removed.iter().skip(1) {
            edits.push(DeclarationEdit {
                file: origin,
                removed: Some(span),
                added: None,
                shares_place: false,
                after: None,
            });
        }

        edits.push(DeclarationEdit {
            file: origin,
            removed: removed.first().copied(),
            added: news.next().map(|stmt| (stmt, vis)),
            shares_place: false,
            after: if removed.is_empty() {
                anchor
            } else {
                None
            },
        });
        // The rest of the new ones, in the place the first old one had.
        edits.extend(news.map(|stmt| DeclarationEdit {
            file: origin,
            removed: None,
            added: Some((stmt, vis)),
            shares_place: true,
            after: None,
        }));

        let mut edited = self.ide_edit_declarations(&edits)?;

        // A body that stopped at a syntax error reports that error too.
        edited.errors.extend(syntax_errors);
        edited.placed = Some((block, range));
        edited.names = self.ide_names_touched(&edits).1;
        edited.plain = edited.redeclared == 0
            && found.iter().all(|&id| {
                matches!(&self.entity(id).kind, EntityKind::Decl { decl, .. } if plain_declaration(decl))
            })
            && shadowed.iter().all(|decl| plain_declaration(decl))
            && edit_stmts.iter().all(|stmt| {
                matches!(&stmt.kind, ast::StmtKind::Decl(d) if plain_declaration(d))
            });
        Ok(edited)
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
    pub(in crate::ide) fn ide_forget_procs_within(
        &mut self,
        span: Span,
        errors: &mut Vec<Diagnostic>,
        used: &mut Vec<ProcId>,
    ) {
        let inside: Vec<ProcId> = self
            .pr
            .ids()
            .filter(|&id| {
                let p = self.proc(id).span;

                p.file == span.file && span.start <= p.start && p.end <= span.end
            })
            .collect();

        let mut gone: Vec<ProcId> = Vec::new();

        if let Some(facts) = self.ed.facts_mut() {
            for p in inside {
                errors.extend(facts.errors_of(Owner::Body(p)));
                errors.extend(facts.errors_of(Owner::Signature(p)));
                used.extend(facts.selected_polymorphs.of(Owner::Body(p)));
                used.extend(facts.tried_instances.of(Owner::Body(p)));
                used.extend(facts.needed_bodies.of(Owner::Body(p)));
                facts.polymorph_summaries = None;
                facts.gone.insert(p);
                facts.retract(Owner::Body(p));
                facts.retract(Owner::Signature(p));
                gone.push(p);
            }
        }

        self.pr.body_queue.retain(|id| !gone.contains(id));
    }

    /// Whether an edit took `id` away: the compile keeps it in its tables.
    pub(super) fn ide_gone(&self, id: ProcId) -> bool {
        self.ed
            .facts()
            .is_some_and(|facts| facts.gone.contains(&id))
    }

    /// Takes back what the editor recorded for a declaration that is going: its resolution,
    /// and the body and signature of the procedure it made.
    fn ide_forget_entity(
        &mut self,
        id: EntityId,
        errors: &mut Vec<Diagnostic>,
        used: &mut Vec<ProcId>,
    ) {
        // What an alias (`B :: A;`) resolves to is another declaration's, which stays.
        let alias = matches!(
            &self.entity(id).kind,
            EntityKind::Decl { decl, .. } if matches!(
                decl.value.get_parsed().map(|v| &v.kind),
                Some(ast::ExprKind::Ident(_) | ast::ExprKind::Member(..))
            )
        );
        let made = match &self.entity(id).state {
            EntityState::Done(Resolved::Proc(p)) if !alias => Some(*p),
            _ => None,
        };
        // A struct it made had its members laid out under an owner of their own.
        let laid_out = match &self.entity(id).state {
            EntityState::Done(Resolved::Const {
                value: Value::Type(t),
                ..
            }) if !alias => match *self.ty.types.kind(*t) {
                TypeKind::Struct(s) => Some(s),
                _ => None,
            },
            _ => None,
        };

        let instances = self.ide_forget_instances_made_for(id);

        if let Some(facts) = self.ed.facts_mut() {
            errors.extend(facts.errors_of(Owner::Entity(id)));
            facts.retract(Owner::Entity(id));

            for s in instances {
                errors.extend(facts.errors_of(Owner::Layout(s)));
                facts.retract(Owner::Layout(s));
            }

            if let Some(s) = laid_out {
                errors.extend(facts.errors_of(Owner::Layout(s)));
                facts.retract(Owner::Layout(s));
            }

            if let Some(p) = made {
                errors.extend(facts.errors_of(Owner::Body(p)));
                errors.extend(facts.errors_of(Owner::Signature(p)));
                used.extend(facts.selected_polymorphs.of(Owner::Body(p)));
                used.extend(facts.tried_instances.of(Owner::Body(p)));
                used.extend(facts.needed_bodies.of(Owner::Body(p)));
                // The summaries of the polymorphic procedures were kept as they stood; one that
                // goes is made again from the live compile when they are asked for.
                facts.polymorph_summaries = None;
                facts.gone.insert(p);
                facts.retract(Owner::Body(p));
                facts.retract(Owner::Signature(p));
            }
        }

        if let Some(p) = made {
            self.pr.body_queue.retain(|&queued| queued != p);
        }
    }

    /// Checks `out.bodies` again, then the bodies their checks queued, and takes back the
    /// instances they no longer use.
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

        // What the bodies selected before: an instance they no longer ask for (its types are
        // ones the edit made again) is not one a fresh check would make.
        let used: Vec<ProcId> = self.ed.facts().map_or_else(Vec::new, |facts| {
            first
                .iter()
                .flat_map(|&id| {
                    let owner = Owner::Body(id);

                    let mut asked = facts.selected_polymorphs.of(owner);

                    asked.extend(facts.tried_instances.of(owner));
                    asked
                })
                .collect()
        });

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

        out.taken_back.extend(self.ide_drop_unused(&used));

        // A library body checked only for those that use it, which no code does (the program
        // itself does: `runtime_entry` calls `main`), is one a check of the text leaves for the
        // lints: what it fails with is theirs to report, and no answer shows it.
        let unreported: Vec<ProcId> = out
            .bodies
            .iter()
            .copied()
            .filter(|&id| self.ide_on_demand(id) && !self.ide_used(id, false))
            .collect();

        if let Some(ide) = self.ed.facts_mut() {
            out.errors = Vec::new();

            for &id in &out.bodies {
                let errors = ide.errors.retract(Owner::Body(id));

                if unreported.contains(&id) {
                    for error in errors {
                        ide.errors.push(Owner::Body(id), error);
                    }
                } else {
                    out.errors.extend(errors);
                }
            }
        }
    }
}
