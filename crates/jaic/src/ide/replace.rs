//! Replacing the body of one procedure in a finished compile: the new text is parsed alone, set
//! in a source of its own, and checked again. Nothing after the body in its file moves.
use std::sync::Arc;

use crate::ast::{self, ExprKind as E, StmtKind as S, walk::Node};
use crate::diagnostics::{Code, Diagnostic};
use crate::ide::Recorder;
use crate::sema::Compiler;
use crate::sema::procs::BodyState;
use crate::sema::value::ProcId;
use crate::source::FileId;
use crate::source::{SourceFile, Span};

/// Why a body could not be replaced in place; the caller checks the whole program instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The compile records no editor facts, or never checked this body.
    NotChecked,
    /// The procedure has no body, is polymorphic or a macro, or is an instance of one: its body
    /// is checked once per use, not once.
    NoSingleBody,
    /// The old or the new body declares a constant, procedure, type, import or compile-time run
    /// of its own, which the compile keeps beyond the body.
    Declares,
    /// The new text is not one block that ends where the text ends, or the old or new body
    /// holds a construct read leniently (`File::lenient`), which the file's parse reports.
    Syntax,
    /// Another body failed at the old body's text: one around it, which a syntax error in here
    /// stops too. It must be checked again with this one.
    FailedAround,
    /// The new body needs compile-time code run (a polymorph instantiated that runs code, say),
    /// which a finished compile no longer does (`release_lowered_code`). Unlike the others,
    /// this is found by checking the body: the compile holds part of the new body's facts and
    /// must be checked again rather than used.
    NeedsCompileTime,
    /// The new body changes which instances of a generic struct are in use (see
    /// `instances.rs`). Found by checking the body, as `NeedsCompileTime` is.
    Instances,
}

/// What replacing a body changed in the errors of the compile.
#[derive(Debug, Default)]
pub struct Replaced {
    /// The errors of the new body and of the instances it made.
    pub errors: Vec<Diagnostic>,
    /// The errors the old body had made, which the compile no longer has. They need not lie in
    /// the body: an error in a library's compile-time code, reported because the old body
    /// instantiated it, is the old body's.
    pub taken_back: Vec<Diagnostic>,
    /// Whether the instances and library bodies the body uses are not the ones the old body used:
    /// an instance was made or taken back, so the facts of other bodies changed with it. What was
    /// classified or answered from the compile before cannot be spliced with the new body's.
    pub reaches_beyond: bool,
    /// The source the new body is read as. Checking a body can load files before the source is
    /// added, so it is not the next one there was.
    pub segment: FileId,
}

impl Refused {
    /// The compile changed before the refusal: it answers for neither text.
    pub fn changed_compile(self) -> bool {
        matches!(self, Self::NeedsCompileTime | Self::Instances)
    }
}

impl Compiler {
    /// Replace the body of `id` by the block at `body` (its `{` to its `}`) of `text`, the
    /// whole file as it is now, and check it again. What the old body recorded is taken back, so
    /// the facts end as a fresh compile of the edited file leaves them; errors in the new body
    /// (and in the instances it made) are returned, and the old body's warnings are dropped.
    /// `Err` means nothing changed, unless `Refused::changed_compile`. The errors the old body
    /// made are given back as [`Replaced::taken_back`].
    ///
    /// `text` becomes a source of its own (see `SourceFile::segment`) that only the new body
    /// points into, at the offsets it has in `text`; the spans of everything else stay as they
    /// were, so the cost is that of the body.
    pub fn ide_replace_body(
        &mut self,
        id: ProcId,
        text: &Arc<str>,
        body: std::ops::Range<usize>,
    ) -> Result<Replaced, Refused> {
        self.ide_replace_body_with(id, text, body, None)
    }

    /// [`Self::ide_replace_body`], given the parse [`EditParse::of`] made of `text` ahead
    /// (`None`: it is made here, when the body does not parse strictly).
    pub fn ide_replace_body_with(
        &mut self,
        id: ProcId,
        text: &Arc<str>,
        body: std::ops::Range<usize>,
        ahead: Option<EditParse>,
    ) -> Result<Replaced, Refused> {
        let info = self.proc(id);

        if self.ed.facts().is_none() || !self.body_was_checked(id) {
            return Err(Refused::NotChecked);
        }

        let Some(old) = info.lit.body() else {
            return Err(Refused::NoSingleBody);
        };

        // An instance shares its body with the polymorphic procedure and the other instances, and
        // a `#bake_arguments` copy has one of its own made from it.
        let shared = self.pr.procs.iter().enumerate().any(|(i, p)| {
            i != id.0 as usize
                && (Arc::ptr_eq(&p.lit.header, &info.lit.header)
                    || p.lit.body_span() == Some(old.span))
        });

        if info.is_poly || info.is_macro || !info.instances.is_empty() || shared {
            return Err(Refused::NoSingleBody);
        }

        if !is_plain(&old.stmts) {
            return Err(Refused::Declares);
        }

        if self.parse_error_across(old.span) {
            return Err(Refused::Syntax);
        }

        let (header, span) = (info.lit.header.clone(), old.span);
        let (file, first, last) = self.block_lines(span);
        let path = self.src.sources.get(span.file).path.clone();
        let source = SourceFile::segment(path, text.clone(), file, (first, last), body.start);
        let seg = self.src.sources.add_file(source);
        let strict = crate::lexer::lex(seg, text.get(body.clone()).ok_or(Refused::Syntax)?)
            .ok()
            .and_then(|mut tokens| {
                for token in tokens.iter_mut() {
                    token.span.start += body.start as u32;
                    token.span.end += body.start as u32;
                }

                crate::parser::parse_block(text, tokens).ok()
            });
        let inside = |s: Span| s.file == span.file && span.start <= s.start && s.end <= span.end;
        // A body that does not parse is read as a fresh compile reads it, when its syntax
        // errors are the document's only ones.
        let (block, lenient, syntax_errors) = if let Some((block, lenient)) = strict {
            (block, lenient, Vec::new())
        } else if self.parse_errors_beside(file, span) {
            return Err(Refused::Syntax);
        } else {
            recovered_body(seg, text, &body, ahead).ok_or(Refused::Syntax)?
        };

        if self
            .ed
            .facts()
            .is_some_and(|facts| facts.another_failed_at(id, &inside))
        {
            return Err(Refused::FailedAround);
        }

        let was_lenient = self
            .ed
            .facts()
            .and_then(|facts| facts.trees.get(&span.file))
            .is_some_and(|tree| tree.file.lenient.iter().any(|l| inside(l.span)));

        if !lenient.is_empty() || was_lenient {
            return Err(Refused::Syntax);
        }

        if !is_plain(&block.stmts) {
            return Err(Refused::Declares);
        }

        let lines = text[body].matches('\n').count() as u32 + 1;

        self.src.sources.replace_lines(file, first, last, lines);
        // The body's own warnings: in it, or at its header (a missing return, with a note on the
        // closing brace) and so outside the body's span.
        let header_span = header.span;

        self.diag.warnings.retain(|w| {
            let own = w.code == Code::ProcNotAllControl && w.span == header_span;

            !(inside(w.span) || own || w.notes.iter().any(|(s, _)| inside(*s)))
        });

        // The old body's syntax errors (a statement typed half-way) give way to the new one's.
        if let Some(facts) = self.ed.facts_mut() {
            facts.parse_errors.retain(|d| !inside(d.span));
            facts.parse_errors.extend(syntax_errors.iter().cloned());

            if let Some(tree) = facts.trees.get_mut(&span.file).and_then(Arc::get_mut) {
                tree.diagnostics.retain(|d| !inside(d.span));
            }
        }

        self.pr.procs[id.0 as usize].lit = Arc::new(ast::ProcLit::new(header, Some(block)));
        let made = self.pr.procs.len();
        let entities_before = self.ns.entities.len();
        let used = self.ed.facts().map_or_else(Vec::new, |facts| {
            let owner = crate::ide::Owner::Body(id);
            let mut used = facts.selected_polymorphs.of(owner);

            used.extend(facts.tried_instances.of(owner));
            used.extend(facts.needed_bodies.of(owner));
            used
        });
        let instances_before = self.ide_instances_in_use();
        let macros_before = self.ide_expanded_macros();
        let closed_before = self.ed.facts().map_or(0, |facts| facts.closed_calls);
        let mut taken_back: Vec<Diagnostic> = self.ed.facts().map_or_else(Vec::new, |facts| {
            let audited = facts.audited.iter().filter(|(by, _)| *by == id);

            facts
                .errors
                .of(crate::ide::Owner::Body(id))
                .cloned()
                .chain(audited.map(|(_, error)| error.clone()))
                .collect()
        });

        self.ide_unplace_instances(span);

        let queued = self.pr.body_queue.len();
        let mut lowered = crate::fxhash::HashSet::default();
        let _ = self.ide_recheck_body(id);

        // The instances the body made are queued, not lowered: a fresh compile lowers them too,
        // and their facts (the colors of their bodies) come from that.
        while self.pr.body_queue.len() > queued {
            let Some(next) = self.pr.body_queue.pop() else {
                break;
            };

            if lowered.insert(next) && self.proc(next).body_state == BodyState::Queued {
                let _ = self.ide_recheck_body(next);
            }
        }

        // A fresh compile reports each syntax error, not only the one the body stopped at.
        self.ed.errors(syntax_errors.iter().map(|e| (id, e)));

        self.ide_unsketch_instantiated(id, made);

        // The body and the instances it made: other bodies checked meanwhile (a library body
        // the lints asked for) keep what they recorded.
        let ours: Vec<crate::ide::Owner> = std::iter::once(id)
            .chain(self.pr.ids_from(made))
            .map(crate::ide::Owner::Body)
            .collect();

        // What the body declares and never reached (it stopped at an error first).
        let unreached = self.ide_audit_declared(made, entities_before);

        // The check asked for code to run (see `NeedsCompileTime`): in the body, or in a
        // declaration or struct instance the body reached first (`Vec3 :: Vec(3, float32)`).
        if self
            .ed
            .facts()
            .is_some_and(|ide| ide.closed_calls != closed_before)
        {
            return Err(Refused::NeedsCompileTime);
        }

        // What only the old body used (an instance) is not what a fresh compile makes.
        taken_back.extend(self.ide_drop_unused(&used));

        let Ok((placed, had)) = self.ide_place_instances() else {
            return Err(Refused::Instances);
        };

        taken_back.extend(had);
        let macros_changed = self.ide_settle_macros(&macros_before);

        // An instance of a procedure without a body (`#intrinsic`) has its parameters recorded
        // from its signature, as a check of the whole program does.
        self.ide_note_bodiless(made);

        if self.ide_instances_in_use() != instances_before {
            return Err(Refused::Instances);
        }

        let uses_now = |facts: &crate::ide::IdeFacts| {
            let owner = crate::ide::Owner::Body(id);
            let mut now = facts.selected_polymorphs.of(owner);

            now.extend(facts.tried_instances.of(owner));
            now.extend(facts.needed_bodies.of(owner));
            now.sort();
            now.dedup();
            now
        };
        let mut before = used;

        before.sort();
        before.dedup();

        let mut reaches_beyond = self
            .ed
            .facts()
            .is_some_and(|facts| uses_now(facts) != before);

        reaches_beyond |= macros_changed;
        reaches_beyond |= self.ide_note_never_returns();
        let Some(ide) = self.ed.facts_mut() else {
            return Ok(Replaced {
                segment: seg,
                ..Replaced::default()
            });
        };

        // An error in the new text can belong to a declaration the body asked for, which failed
        // (a polymorphic procedure named without arguments): it stays that declaration's, and
        // the program reports it.
        let elsewhere: Vec<Diagnostic> = ide
            .errors
            .iter_owned()
            .filter(|(owner, error)| error.span.file == seg && !ours.contains(owner))
            .map(|(_, error)| error.clone())
            .collect();

        Ok(Replaced {
            errors: ours
                .into_iter()
                .flat_map(|owner| ide.errors.retract(owner))
                .chain(elsewhere)
                .chain(placed)
                .chain(unreached)
                .collect(),
            taken_back,
            reaches_beyond,
            segment: seg,
        })
    }

    /// A polymorphic procedure the body of `id` instantiates (or reached through the instances it
    /// made, from `made` on) is no longer one nothing calls: its sketch, made while the body did
    /// not reach it, is taken back, as a fresh compile makes sketches only of those nothing
    /// instantiates.
    fn ide_unsketch_instantiated(&mut self, id: ProcId, made: usize) {
        let Some(facts) = self.ed.facts() else {
            return;
        };
        let mut reached: Vec<ProcId> = facts.selected_polymorphs.of(crate::ide::Owner::Body(id));

        reached.extend(self.pr.ids_from(made));
        self.ide_unsketch(&reached);
    }

    /// The polymorphic procedures that have an instance among `reached` lose their sketches.
    pub(super) fn ide_unsketch(&mut self, reached: &[ProcId]) {
        let origins: Vec<ProcId> = self
            .pr
            .iter()
            .filter(|(_, p)| p.instances.values().any(|i| reached.contains(i)))
            .map(|(origin, _)| origin)
            // An instance that only overload resolution made (a call that did not pick it) is
            // not one a fresh check leaves the sketch out for.
            .filter(|&origin| self.ide_instantiated(origin))
            .collect();

        self.ide_forget_sketches(origins);
    }

    /// The sketches of the polymorphic procedures and macros `origins` go.
    pub(super) fn ide_forget_sketches(&mut self, origins: Vec<ProcId>) {
        if let Some(facts) = self.ed.facts_mut() {
            for origin in origins {
                facts.retract(crate::ide::Owner::Sketch(origin));

                for made in facts.sketched.remove(&origin).into_iter().flatten() {
                    facts.retract(crate::ide::Owner::Body(ProcId(made as u32)));
                    facts.retract(crate::ide::Owner::Signature(ProcId(made as u32)));
                }
            }
        }
    }

    /// Whether a syntax error covers part of the block at `span` and text outside it (a string
    /// left open runs to the next quote): it is not the block's, to go with its text.
    fn parse_error_across(&self, span: Span) -> bool {
        self.ed.facts().is_some_and(|facts| {
            facts.parse_errors.iter().any(|e| {
                let at = e.span;

                at.file == span.file
                    && at.start < span.end
                    && span.start < at.end
                    && !(span.start <= at.start && at.end <= span.end)
            })
        })
    }

    /// Whether the document `file` has a syntax error outside the block at `span` (in its own
    /// text or a body replaced since).
    fn parse_errors_beside(&self, file: crate::source::FileId, span: Span) -> bool {
        let inside = |s: Span| s.file == span.file && span.start <= s.start && s.end <= span.end;

        self.ed.facts().is_some_and(|facts| {
            facts.parse_errors.iter().any(|e| {
                let of = self.src.sources.get(e.span.file).segment_of();

                !inside(e.span) && of.map_or(e.span.file, |s| s.of) == file
            })
        })
    }

    /// Whether `id` is a library procedure whose body is checked only for those that use it: in
    /// a file the editor does not check whole (`ide_wants`, asked before), the bodies of what it
    /// declares are checked as something uses them (`Compiler::library_body`).
    pub(crate) fn ide_on_demand(&self, id: ProcId) -> bool {
        let file = self.proc(id).span.file;

        self.library_body(id)
            && self
                .ed
                .facts()
                .is_some_and(|facts| facts.wanted.get(&file) == Some(&false))
    }

    /// Whether a fresh compile would still check `id`, an instance or a procedure checked on
    /// demand (`ide_on_demand`): some owner uses it that is neither, or one that is itself still
    /// used so.
    pub(super) fn ide_still_used(&self, id: ProcId) -> bool {
        self.ide_used(id, true)
    }

    /// [`Self::ide_still_used`]; `by_program` says whether the program itself (a procedure the
    /// compiler calls, as the entry point) counts as a user.
    pub(super) fn ide_used(&self, id: ProcId, by_program: bool) -> bool {
        let Some(facts) = self.ed.facts() else {
            return true;
        };
        let mut seen = crate::fxhash::HashSet::default();
        let mut work = vec![id];

        seen.insert(id);

        while let Some(used) = work.pop() {
            let owners = facts
                .selected_polymorphs
                .owners_of(&used)
                .chain(facts.tried_instances.owners_of(&used))
                .chain(facts.needed_bodies.owners_of(&used));

            for owner in owners {
                match owner {
                    crate::ide::Owner::Body(by) | crate::ide::Owner::Signature(by)
                        if self.proc(by).bindings.is_some() || self.ide_on_demand(by) =>
                    {
                        if seen.insert(by) {
                            work.push(by);
                        }
                    }
                    crate::ide::Owner::Top if !by_program => {}
                    _ => return true,
                }
            }
        }

        false
    }

    /// The procedure whose body block contains `start..end` of `file` (the innermost one), and
    /// the block's span: what a caller needs to ask for that body to be replaced. `file` is
    /// the file a body's spans are in, so the segment of a body already replaced, not the file
    /// it came from. A body the edit touches the braces of is not found.
    pub fn ide_body_containing(
        &self,
        file: crate::source::FileId,
        start: u32,
        end: u32,
    ) -> Option<(ProcId, crate::source::Span)> {
        self.pr
            .iter()
            .filter_map(|(id, p)| Some((id, p.lit.body_span()?)))
            .filter(|(id, _)| self.body_was_checked(*id))
            .filter(|(_, span)| span.file == file && span.start < start && end < span.end)
            .min_by_key(|(_, span)| span.end - span.start)
            // Compile-time code ran this body: its results (a `#run`'s value, an inserted
            // declaration) came from the old text, and a finished compile cannot run it again.
            .filter(|(id, _)| !self.ide_ran_at_compile_time(*id))
    }

    /// The owner of what is recorded for the calls in the innermost procedure body containing
    /// `start..end` of `file` that no check has run (a library procedure nothing reaches),
    /// `None` when there is none.
    pub(super) fn ide_unchecked_body_containing(
        &self,
        file: crate::source::FileId,
        start: u32,
        end: u32,
    ) -> Option<crate::ide::Owner> {
        self.pr
            .iter()
            .filter(|(id, p)| {
                matches!(p.body_state, BodyState::NotNeeded | BodyState::Deferred)
                    && !self.ed.facts().is_some_and(|facts| facts.gone.contains(id))
            })
            .filter_map(|(id, p)| Some((id, p.lit.body_span()?)))
            .filter(|(_, span)| span.file == file && span.start < start && end < span.end)
            .min_by_key(|(_, span)| span.end - span.start)
            .map(|(id, _)| crate::ide::Owner::Callees(id))
    }

    /// The owner of what is recorded for a call in the header of a procedure (a `#modify` block, a
    /// default argument): the procedure's, taken back with the calls of a body that no check has
    /// run when a declaration they looked up changes. `None` when `start..end` of `file` is not
    /// in a header.
    pub(super) fn ide_header_containing(
        &self,
        file: crate::source::FileId,
        start: u32,
        end: u32,
    ) -> Option<crate::ide::Owner> {
        self.pr
            .iter()
            .filter(|(id, p)| {
                p.span.file == file
                    && p.span.start <= start
                    && end <= p.span.end
                    && p.lit
                        .body_span()
                        .is_none_or(|b| !(b.start <= start && end <= b.end))
                    && !self.ed.facts().is_some_and(|facts| facts.gone.contains(id))
            })
            .min_by_key(|(id, p)| (p.span.end - p.span.start, id.0))
            .map(|(id, _)| crate::ide::Owner::Callees(id))
    }

    /// The body of `id` was checked, and either passed or failed in a way the editor check
    /// recorded (it is checked again as a whole when something asks).
    pub(super) fn body_was_checked(&self, id: ProcId) -> bool {
        // One an edit took away (see `ide_edit_declarations`) was checked, and is no body now.
        if self
            .ed
            .facts()
            .is_some_and(|facts| facts.gone.contains(&id))
        {
            return false;
        }

        match self.proc(id).body_state {
            BodyState::Done => true,
            // A body that failed while it waited for something in progress (its own signature)
            // is not remembered as a lenient failure, but its attempt reported errors.
            BodyState::Queued => {
                self.pr.lenient_failures.contains_key(&id)
                    || self
                        .ed
                        .facts()
                        .is_some_and(|facts| facts.provisional_errors.contains_key(&id))
            }
            _ => false,
        }
    }

    /// The file whose own text numbers the lines of the block at `span`, and the first and last
    /// of them: for a block already replaced, the lines the first replacement took.
    pub(super) fn block_lines(
        &self,
        span: crate::source::Span,
    ) -> (crate::source::FileId, u32, u32) {
        let source = self.src.sources.get(span.file);

        match source.segment_of() {
            Some(segment) => (segment.of, segment.line, segment.last),
            None => (
                span.file,
                source.line_col(span.start).0,
                source
                    .line_col(span.end.saturating_sub(1).max(span.start))
                    .0,
            ),
        }
    }
}

/// A whole file's recovering parse, made where nothing waits for it (a worker thread) for the
/// body of a procedure to be replaced from (`Compiler::ide_replace_body_with`): its spans name
/// no file yet.
pub struct EditParse(crate::parser::IdeParse);

impl EditParse {
    /// The parse of `text`.
    pub fn of(text: &str) -> Self {
        Self(crate::parser::parse_file_ide(
            ast::relocate::PLACEHOLDER_FILE,
            text,
        ))
    }
}

/// The block at `body` of `text` as an editor's parse of the whole file (as file `seg`) reads it,
/// with what it reads leniently and the syntax errors: for a body that does not parse, as a
/// fresh compile of `text` has it. `None` when a syntax error is outside the block, or no block
/// is read at `body` (an unclosed comment or brace reaches past it). `ahead` is the parse of
/// `text` made beforehand, else it is made here.
fn recovered_body(
    seg: crate::source::FileId,
    text: &str,
    body: &std::ops::Range<usize>,
    ahead: Option<EditParse>,
) -> Option<(ast::Block, Vec<ast::ParsedLeniency>, Vec<Diagnostic>)> {
    let made_ahead = ahead.is_some();
    let mut parsed = match ahead {
        Some(EditParse(parsed)) => parsed,
        None => crate::parser::parse_file_ide(seg, text),
    };
    let within = |s: Span| body.start as u32 <= s.start && s.end <= body.end as u32;

    if !parsed.diagnostics.iter().all(|d| within(d.span)) {
        return None;
    }

    let mut found = None;
    let mut look = vec![&parsed.file.stmts[..]];

    while let Some(stmts) = look.pop() {
        ast::walk::walk(stmts, &mut |node, _| {
            if let Node::Expr(e) = node
                && let E::Proc(lit) = &e.kind
                && let Some(block) = lit.body()
            {
                if block.span.start as usize == body.start && block.span.end as usize == body.end {
                    found = Some(block.clone());
                } else {
                    look.push(&block.stmts);
                }
            }

            found.is_none()
        });
    }

    let mut lenient: Vec<ast::ParsedLeniency> = parsed
        .file
        .lenient
        .iter()
        .filter(|l| within(l.span))
        .copied()
        .collect();
    let mut found = found?;
    let mut diagnostics = std::mem::take(&mut parsed.diagnostics);

    if made_ahead {
        // Its spans name no file: they name the segment, as a parse made here would. What was
        // shared with the tree it came from is rewritten there too, which is dropped unread.
        let mut to = |span: &mut Span| {
            if span.file == ast::relocate::PLACEHOLDER_FILE {
                span.file = seg;
            }
        };

        ast::relocate::relocate_block(&mut found, seg);

        for l in &mut lenient {
            to(&mut l.span);
        }

        for d in &mut diagnostics {
            d.spans_mut(&mut to);
        }
    }

    Some((found, lenient, diagnostics))
}

/// Whether `stmts` declare nothing the compile keeps after the body is checked again: no
/// constant, procedure, struct, enum, `#run`, `#insert`, `#code`, `#import`, `#load` or assembly.
/// A constant is an entity of its own: what resolving its value recorded stays at the spans of
/// the old text when the body is replaced.
fn is_plain(stmts: &[ast::Stmt]) -> bool {
    let mut plain = true;

    ast::walk::walk(stmts, &mut |node, _| {
        let declares = match node {
            Node::Expr(e) => matches!(
                e.kind,
                E::Proc(_)
                    | E::Struct(_)
                    | E::Enum(_)
                    | E::Run { .. }
                    | E::Code(..)
                    | E::Insert(_)
                    | E::Asm(_)
            ),
            Node::Stmt(s) => match &s.kind {
                S::Decl(decl) => decl.kind == ast::DeclKind::Const,
                S::Run(_)
                | S::Insert(_)
                | S::Import(_)
                | S::Load {
                    ..
                }
                | S::AddContext(_) => true,
                _ => false,
            },
        };

        plain &= !declares;
        plain
    });
    plain
}

/// Whether a procedure that `stmts` declare writes a struct or an enum in its body: such a type
/// is laid out with the facts of its members only by a check of the whole program.
pub(super) fn declares_a_type_in_a_body(stmts: &[ast::Stmt]) -> bool {
    stmts.iter().any(|stmt| match &stmt.kind {
        S::Decl(d) => match d.value.get_parsed().map(|v| &v.kind) {
            Some(E::Proc(lit)) => lit.body().is_some_and(|b| declares_a_type(&b.stmts)),
            _ => false,
        },
        _ => false,
    })
}

/// Whether `stmts` write a struct or an enum anywhere in them, in a procedure's body too.
fn declares_a_type(stmts: &[ast::Stmt]) -> bool {
    let mut found = false;
    let mut inner: Vec<&[ast::Stmt]> = Vec::new();

    ast::walk::walk(stmts, &mut |node, _| {
        if let Node::Expr(e) = node {
            match &e.kind {
                E::Proc(lit) => inner.extend(lit.body().map(|b| b.stmts.as_slice())),
                E::Struct(_) | E::Enum(_) => found = true,
                _ => {}
            }
        }

        !found
    });

    found || inner.into_iter().any(declares_a_type)
}

/// Whether the members of `lit` are named, or numbered by literals and arithmetic on them: an
/// enum with any other value (a name, a call) asks the compile to evaluate code.
fn plain_enum(lit: &ast::EnumLit) -> bool {
    fn plain(expr: &ast::Expr) -> bool {
        match &expr.kind {
            E::Int(..) | E::Bool(_) | E::Str(_) => true,
            E::Unary(_, a) => plain(a),
            E::Binary(_, a, b) => plain(a) && plain(b),
            _ => false,
        }
    }

    lit.base
        .as_ref()
        .is_none_or(|b| matches!(b.kind, E::Ident(_, _)))
        && lit.items.iter().all(|item| match item {
            ast::EnumItem::Member(m) => m.value.as_ref().is_none_or(plain),
            _ => false,
        })
}

/// Whether `stmts` hold anything that runs compile-time code or loads more source (`#run`,
/// `#insert`, `#code`, `#import`, `#load`, `#asm`, `#add_context`): what a finished compile cannot
/// do again, however plain the rest is.
pub(super) fn runs_code(stmts: &[ast::Stmt]) -> bool {
    let mut found = false;
    let mut inner: Vec<&[ast::Stmt]> = Vec::new();

    ast::walk::walk(stmts, &mut |node, _| {
        found |= match node {
            Node::Expr(e) => {
                // The walk does not enter these: what they hold is looked at below.
                match &e.kind {
                    E::Proc(lit) => inner.extend(lit.body().map(|b| b.stmts.as_slice())),
                    E::Struct(lit) => {
                        inner.push(&lit.body);
                        inner.extend(lit.modify.iter().map(|b| b.stmts.as_slice()));
                    }
                    E::Enum(lit) => found |= !plain_enum(lit),
                    _ => {}
                }

                matches!(
                    e.kind,
                    E::Run { .. } | E::Code(..) | E::Insert(_) | E::Asm(_)
                )
            }
            Node::Stmt(s) => matches!(
                &s.kind,
                S::Run(_) | S::Insert(_) | S::Import(_) | S::Load { .. } | S::AddContext(_)
            ),
        };
        !found
    });

    found || inner.into_iter().any(runs_code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_declaration_that_runs_code_anywhere_in_it_is_found() {
        let parse = |text: &str| {
            let text: Arc<str> = text.into();
            let range = 0..text.len();

            crate::parser::parse_decl_range(crate::source::FileId(0), &text, range, None).unwrap()
        };

        assert!(runs_code(&[parse("f :: () { #insert \"x := 1;\"; }")]));
        assert!(runs_code(&[parse("f :: () { if true { #run g(); } }")]));
        assert!(runs_code(&[parse("K :: #run g();")]));
        assert!(!runs_code(&[parse("f :: () { x := 1; }")]));
    }

    #[test]
    fn a_body_that_declares_something_is_not_plain() {
        let parse = |text: &str| {
            let tokens = crate::lexer::lex(crate::source::FileId(0), text).unwrap();

            crate::parser::parse_block(text, tokens).unwrap().0
        };

        assert!(is_plain(&parse("{ x := 1; y := x + 2; }").stmts));
        assert!(!is_plain(&parse("{ f := () { }; }").stmts));
        assert!(!is_plain(&parse("{ #run foo(); }").stmts));
        assert!(!is_plain(&parse("{ k :: P.{ a = 1 }; }").stmts));
        assert!(!is_plain(&parse("{ P :: struct { a: int; }; }").stmts));
    }

    #[test]
    fn an_enum_of_named_and_numbered_members_is_plain_and_one_that_calls_is_not() {
        let parse = |text: &str| {
            let text: Arc<str> = text.into();
            let range = 0..text.len();

            crate::parser::parse_decl_range(crate::source::FileId(0), &text, range, None).unwrap()
        };

        assert!(!runs_code(&[parse(
            "C :: enum { A; B :: 2; D :: 1 << 3; }"
        )]));
        assert!(!runs_code(&[parse("C :: enum u8 { A; B; }")]));
        assert!(runs_code(&[parse("C :: enum { A :: f(); }")]));
        assert!(runs_code(&[parse("C :: enum { A; #insert \"B;\"; }")]));
    }
}
