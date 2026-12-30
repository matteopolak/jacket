//! The compiler's handle on an editor analysis. A batch compile has an idle `Editor`: every
//! event method returns at once, so recording costs the checker one branch per site.
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::interval::Interval;
use super::owned::Owner;
use super::recorder::ErrorMark;
use super::recorder::Frame;
use super::values::Narrowing;
use super::{IdeFacts, Recorder};
use crate::ast::{self, BinOp};
use crate::diagnostics::Code;
use crate::diagnostics::Diagnostic;
use crate::intern::Sym;
use crate::parser::{PlatformTarget, SharedParse, SharedParseReuse};
use crate::sema::{EntityId, ProcId, Result};
use crate::source::{FileId, Span};
use crate::types::TypeId;

/// What checking does after a statement of a block failed (`Editor::stmt_failed`).
pub(crate) enum StmtRecovery {
    /// Stop: the body fails with the error.
    Propagate,
    /// Record the error and go on with the next statement.
    Continue,
    /// Also declare the names the failed declaration did not.
    Declare,
    /// Also check what the statement did not get to and declare its names: compile-time
    /// code it needed was refused, so its values are unknown, not wrong.
    Salvage,
}

/// What the analysis records while a compile runs, plus the lookup tables built over it.
/// Recording is off until `record` is called.
#[derive(Default)]
pub struct Editor {
    /// What the analysis has recorded so far; `None` outside the language server and linter.
    facts: Option<Box<IdeFacts>>,
    /// The facts while a check that only asks a question runs (`set_aside`).
    aside: Option<Box<IdeFacts>>,
    /// Lookups over `facts` and the compiler's tables, built on first use (see `span_index`).
    pub(super) index: RefCell<super::span_index::SpanIndex>,
    /// Contextual type probes may inspect signatures but must never execute code.
    pub(crate) type_probe: bool,
    /// The probe types quoted code (`compiler_get_nodes`): a polymorph's `#modify`, which picks
    /// the types it reports, still runs, as it would where the code is inserted.
    pub(crate) quoted_probe: bool,
    /// Parses shared with other compiles, and this compile's number in it (see
    /// `ParseReuse::begin`). Only read while recording.
    pub parse_reuse: Option<(SharedParseReuse, u64)>,
    /// What a run answered from a snapshot did when it was made, for the note about the run
    /// (`ide_note_run`), which the host's own record cannot give.
    pub(crate) replayed: Option<super::meta::IdeEffects>,
    /// Compile-time code called `exit`: the build stopped where it meant to, rather than being
    /// stopped.
    pub exited: std::cell::Cell<bool>,
    /// The declarations of the program's files, for what a run could have read.
    pub(super) run_items: super::snapshot::RunItems,
    /// The entry file the editor picked, admitted for inspection without authorising imports.
    pub(crate) selected_entry: Option<PathBuf>,
    /// What the rules `jaic` owns read, when only they ask (`jaic::meaning`).
    pub(crate) marks: Option<Box<super::marks::Marks>>,
}

impl Editor {
    /// Starts recording into `facts`.
    pub fn record(&mut self, facts: IdeFacts) {
        self.facts = Some(Box::new(facts));
        *self.index.get_mut() = super::span_index::SpanIndex::default();
    }

    /// Starts keeping the marks the rules `jaic` owns read, without recording for an editor.
    pub fn mark(&mut self, marks: super::marks::Marks) {
        self.marks = Some(Box::new(marks));
    }

    /// Stops recording and hands back what was recorded.
    pub fn stop(&mut self) -> Option<Box<IdeFacts>> {
        *self.index.get_mut() = super::span_index::SpanIndex::default();
        self.facts.take()
    }

    /// Sets recording aside while a check that only asks a question runs, so the expressions it
    /// checks under a guessed type leave no facts. What it makes for good on the way (a struct
    /// it lays out, a signature or a declaration it resolves) is not made again, so `enter`
    /// records that. Whether there was a recording to set aside: a question in a question
    /// leaves it to the outer one. Hand the answer to `put_back`.
    #[inline]
    pub(crate) fn set_aside(&mut self) -> bool {
        if self.facts.is_none() {
            return false;
        }

        self.aside = self.facts.take();
        true
    }

    /// Continues the recording, if `set_aside` stopped it.
    #[inline]
    pub(crate) fn put_back(&mut self, stopped: bool) {
        if stopped {
            self.facts = self.aside.take();
        }
    }

    /// Records into `facts` again, after `stop`.
    pub(crate) fn resume(&mut self, facts: Box<IdeFacts>) {
        self.facts = Some(facts);
        *self.index.get_mut() = super::span_index::SpanIndex::default();
    }

    /// Whether the editor is recording.
    #[inline]
    pub fn is_live(&self) -> bool {
        self.facts.is_some()
    }

    /// The entry file captured when sources were prepared (`Compiler::prepare_sources`):
    /// `None` for a string-only workspace, and never inferred from files added later.
    pub fn selected_entry(&self) -> Option<&Path> {
        self.selected_entry.as_deref()
    }

    /// The recorded facts, or `None` when not recording.
    #[inline]
    pub fn facts(&self) -> Option<&IdeFacts> {
        self.facts.as_deref()
    }

    /// The recorded facts for modification, or `None` when not recording.
    #[inline]
    pub fn facts_mut(&mut self) -> Option<&mut IdeFacts> {
        self.facts.as_deref_mut()
    }
}

impl Recorder for Editor {
    #[inline]
    fn enter(&mut self, owner: Owner) -> Frame {
        let aside = self.aside.is_some();

        self.put_back(aside);

        Frame {
            owner: self.facts.as_mut().map_or(Owner::Top, |facts| {
                std::mem::replace(&mut facts.owner, owner)
            }),
            aside,
        }
    }

    #[inline]
    fn leave(&mut self, frame: Frame) {
        if let Some(facts) = &mut self.facts {
            facts.owner = frame.owner;
        }

        if frame.aside {
            self.set_aside();
        }
    }

    #[inline]
    fn expr_checked(&mut self, span: Span, ok: bool) {
        if let Some(facts) = &mut self.facts {
            if ok {
                facts.failed_exprs.remove(&span);
            } else {
                facts.failed_exprs.insert(span, facts.owner);
            }
        }
    }

    #[inline]
    fn sketch_tried(&mut self, span: Span) {
        if let Some(facts) = self.facts.as_mut().filter(|facts| facts.sketching) {
            facts.sketch_tried.insert(span);
        }
    }

    fn sketch_checked(&self, span: Span) -> bool {
        self.facts()
            .is_some_and(|facts| facts.sketch_tried.contains(&span))
    }

    fn sketch_typed(&self, span: Span) -> bool {
        self.facts()
            .is_some_and(|facts| facts.sketch_types.contains_key(&span))
    }

    #[inline]
    fn named(&mut self, span: Span, ids: &[EntityId]) {
        if let Some(facts) = &mut self.facts {
            facts.last_entity = Some((span, ids[0]));

            if facts.lint {
                for &id in ids {
                    facts.used.insert(facts.owner, id);
                }
            }
        }
    }

    #[inline]
    fn resolved(&mut self, span: Span, id: EntityId) {
        if let Some(facts) = &mut self.facts {
            facts.last_entity = Some((span, id));
        }
    }

    #[inline]
    fn named_using_member(&mut self, member: Sym) {
        if let Some(facts) = &mut self.facts {
            facts.last_using_member = Some(member);
        }
    }

    fn run_failed(&mut self, span: Span, ty: TypeId) {
        if let Some(facts) = &mut self.facts {
            facts
                .failed_runs
                .record(facts.owner, span, ty, |old, new| *old = new);
        }
    }

    fn failed_run_type(&self, span: Span) -> Option<TypeId> {
        self.facts()?.failed_run(span)
    }

    fn inferred(&mut self, span: Span, ty: TypeId) {
        if let Some(facts) = &mut self.facts {
            let seen = facts.inferred_expected.entry(span).or_default();

            if !seen.contains(&ty) {
                seen.push(ty);
            }
        }
    }

    #[inline]
    fn macro_expanded(&mut self, proc: ProcId) {
        if let Some(facts) = &mut self.facts {
            facts.expanded_macros.insert(facts.owner, proc);
        }
    }

    fn macro_returned(&mut self, proc: ProcId) {
        if let Some(facts) = &mut self.facts {
            facts.macro_returners.insert(facts.owner, proc);
        }
    }

    #[inline]
    fn error_mark(&self) -> ErrorMark {
        self.facts
            .as_ref()
            .map_or_else(ErrorMark::default, |facts| {
                facts.error_removals.mark(facts.errors.len())
            })
    }

    fn body_failed(&mut self, id: ProcId, mark: ErrorMark) {
        if let Some(facts) = &mut self.facts {
            let from = facts.error_removals.position(mark);
            let recorded = facts.errors.get(from..).unwrap_or(&[]).to_vec();

            // This attempt's errors replace the earlier attempt's: those are the oldest
            // equal ones, so they go first.
            if let Some(earlier) = facts.provisional_errors.insert(id, recorded) {
                forget_errors_like(facts, &earlier);
            }
        }
    }

    fn body_lowered(&mut self, id: ProcId) {
        let Some(facts) = &mut self.facts else {
            return;
        };
        let Some(earlier) = facts.provisional_errors.remove(&id) else {
            return;
        };

        forget_errors_like(facts, &earlier);
    }

    #[inline]
    fn forget_errors(&mut self, mark: ErrorMark) {
        if let Some(facts) = &mut self.facts {
            facts.errors.truncate(facts.error_removals.position(mark));
        }
    }

    fn entity_failed(
        &mut self,
        id: crate::sema::scope::EntityId,
        error: &crate::diagnostics::Diagnostic,
    ) {
        if let Some(facts) = &mut self.facts {
            let known = facts
                .errors
                .iter()
                .any(|e| e.span == error.span && e.message == error.message);

            if !known {
                facts.errors.push(Owner::Entity(id), error.clone());
                facts.failed_entities.insert(id);
            }
        }
    }

    fn entity_retrying(&mut self, id: crate::sema::scope::EntityId) {
        if let Some(facts) = &mut self.facts
            && facts.failed_entities.remove(&id)
        {
            for (start, length) in facts.errors.stretches_of(|by| by == Owner::Entity(id)) {
                facts.error_removals.push(start, length);
            }

            facts.errors.retract(Owner::Entity(id));
        }
    }

    fn probed(&mut self, proc: ProcId, span: Span) -> bool {
        self.facts
            .as_mut()
            .is_some_and(|facts| facts.note_probe(proc, span))
    }

    fn failed(&mut self, owner: Owner, error: &crate::diagnostics::Diagnostic) {
        if let Some(facts) = &mut self.facts {
            facts.note_failure(owner, error);
        }
    }

    #[inline]
    fn error(&mut self, error: &crate::diagnostics::Diagnostic) {
        if let Some(facts) = &mut self.facts {
            // A declaration resolved during the check of a body recorded its own error. The body
            // then failing with that error does not make it the body's: a replacement of the
            // body would take it back, and the declaration still has it.
            let owned_by_a_declaration =
                matches!(facts.owner, Owner::Body(_) | Owner::Signature(_))
                    && facts.errors.iter_owned().any(|(owner, e)| {
                        matches!(owner, Owner::Entity(_))
                            && e.span == error.span
                            && e.message == error.message
                    });

            if !owned_by_a_declaration {
                let owner = facts.owner_of_error(facts.owner, error);

                facts.errors.push(owner, error.clone());
            }
        }
    }

    fn is_untrusted(&self) -> bool {
        self.facts.as_ref().is_some_and(|facts| facts.untrusted)
    }

    #[inline]
    fn refuse_untrusted(&mut self, span: Span) -> bool {
        match self.facts.as_mut().filter(|facts| facts.untrusted) {
            Some(facts) => {
                facts.refused.push(facts.owner, span);
                true
            }
            None => false,
        }
    }

    #[inline]
    fn refuse_unavailable(&mut self, span: Span) -> bool {
        match self.facts.as_mut() {
            Some(facts) => {
                facts.refused.push(facts.owner, span);
                true
            }
            None => false,
        }
    }

    fn kept_source(
        &self,
        path: &Path,
        bytes: &[u8],
    ) -> Option<(Arc<str>, crate::source::LineIndex)> {
        let (reuse, compile) = self.parse_reuse.as_ref()?;
        reuse.source(*compile, path, bytes)
    }

    fn keep_source(&self, path: &Path, bytes: &[u8], source: &crate::source::SourceFile) {
        if let Some((reuse, compile)) = &self.parse_reuse {
            reuse.keep_source(*compile, path, bytes, &source.text, source.lines());
        }
    }

    fn parse(
        &mut self,
        path: &Path,
        file: FileId,
        platform: Option<PlatformTarget>,
        text: &Arc<str>,
    ) -> Option<Arc<SharedParse>> {
        let facts = self.facts.as_mut()?;
        // An open document's tree is this compile's own, parsed in full, so an edit can move
        // its spans in place (`Compiler::ide_rebase_file`); the documents are few and parse in
        // moments.
        let open = facts.files.iter().any(|f| f == path);
        // A library file read for one platform is not the whole file.
        let keep = facts.keep_lexed
            && !open
            && platform.is_none()
            && path.ancestors().any(|a| facts.under.contains(a));
        let mut lexed = None;
        let shared = if open {
            crate::parser::parse_shared(file, None, text)
        } else if keep {
            // The strict parser over the tokens kept: what the editor's parser gives a file
            // with nothing to recover from.
            let mut make = || match super::marks::Lexed::parse(file, text) {
                Some((Ok(tree), tokens)) => {
                    lexed = Some(tokens);
                    Arc::new(SharedParse {
                        file: tree,
                        diagnostics: Vec::new(),
                    })
                }
                _ => crate::parser::parse_shared(file, None, text),
            };

            match &self.parse_reuse {
                Some((reuse, compile)) => reuse.parse_with(*compile, path, file, None, text, make),
                None => make(),
            }
        } else if let Some((reuse, compile)) = &self.parse_reuse {
            reuse.parse(*compile, path, file, platform, text)
        } else {
            crate::parser::parse_shared(file, platform, text)
        };

        if open {
            facts.trees.insert(file, shared.clone());
        }

        if let Some(lexed) = lexed {
            let mut lexed = lexed;
            let (mut tokens, literals) = lexed.tokens.into_parts();

            tokens.shrink_to_fit();
            lexed.tokens = crate::lexer::TokenList::from_parts(tokens, literals);
            lexed.comments.shrink_to_fit();
            facts.lexed.insert(file, (shared.clone(), Arc::new(lexed)));
        }

        facts
            .parse_errors
            .extend(shared.diagnostics.iter().cloned());

        for error in &shared.diagnostics {
            facts.errors.push(facts.owner, error.clone());
        }

        Some(shared)
    }

    fn instance_failed(&mut self, body: ProcId, error: &Diagnostic) {
        let Some(facts) = &mut self.facts else {
            return;
        };
        let recorded = facts.errors.iter_owned().position(|(owner, e)| {
            owner == Owner::Body(body) && e.span == error.span && e.message == error.message
        });

        if let Some(at) = recorded {
            facts.errors.replace(at, error.clone());
        }
    }

    fn errors<'a>(&mut self, errors: impl IntoIterator<Item = (ProcId, &'a Diagnostic)>) {
        if let Some(facts) = &mut self.facts {
            for (body, error) in errors {
                // The block that failed already recorded the error it returned, or the declaration
                // that failed did. What another body or an instance recorded is theirs: this
                // body asked for it too, and its replacement takes back its own.
                let known = facts.errors.iter_owned().any(|(owner, e)| {
                    (owner == Owner::Body(body) || matches!(owner, Owner::Entity(_)))
                        && e.span == error.span
                        && e.message == error.message
                });

                if !known {
                    let owner = facts.owner_of_error(Owner::Body(body), error);

                    facts.errors.push(owner, error.clone());
                }
            }
        }
    }

    #[inline]
    fn sketching(&self) -> bool {
        self.facts.as_ref().is_some_and(|facts| facts.sketching)
    }

    #[inline]
    fn recovers_exprs(&self) -> bool {
        self.is_live()
    }

    #[inline]
    fn continues_past_errors(&self) -> bool {
        self.is_live() && !self.sketching()
    }

    fn stmt_failed(&self, code: Code, is_decl: bool) -> StmtRecovery {
        if !self.continues_past_errors() {
            StmtRecovery::Propagate
        } else if code.is_unknown_result() {
            StmtRecovery::Salvage
        } else if is_decl {
            StmtRecovery::Declare
        } else {
            StmtRecovery::Continue
        }
    }

    fn keep_going(&mut self, error: Box<Diagnostic>) -> Result<()> {
        match &mut self.facts {
            Some(facts) => {
                let owner = facts.owner_of_error(facts.owner, &error);

                facts.errors.push(owner, *error);
                Ok(())
            }
            None => Err(error),
        }
    }

    fn keep_going_once(&mut self, error: Box<Diagnostic>) -> Result<()> {
        match &mut self.facts {
            Some(facts) => {
                if !facts
                    .errors
                    .iter()
                    .any(|known| known.span == error.span && known.message == error.message)
                {
                    // The import's, not that of the body whose lookup got there first: editing
                    // the body must not take it back, for a later lookup is answered without
                    // trying the import again.
                    facts.errors.push(Owner::Top, *error);
                }

                Ok(())
            }
            None => Err(error),
        }
    }

    #[inline]
    fn checks_every_body(&self) -> bool {
        self.is_live()
    }

    #[inline]
    fn allows_parse_ahead(&self) -> bool {
        !self.is_live()
    }

    fn is_selected_entry(&self, path: &Path) -> bool {
        self.selected_entry.as_deref() == Some(path)
    }

    #[inline]
    fn trusts_reachability(&self) -> bool {
        self.is_live()
    }

    #[inline]
    fn counts_scope_changes(&self) -> bool {
        self.is_live()
    }

    fn signature_only(&mut self, inst: crate::sema::ProcId) {
        if let Some(facts) = &mut self.facts {
            facts.sketch_signatures.insert(facts.owner, inst);
        }
    }

    fn is_signature_only(&self, proc: crate::sema::ProcId) -> bool {
        self.facts
            .as_ref()
            .is_some_and(|facts| facts.sketch_signatures.contains(&proc))
    }

    fn value(&self, n: &Narrowing, expr: &ast::Expr) -> Option<Interval> {
        self.facts()?.eval(n, expr)
    }

    fn compare(&self, n: &Narrowing, op: BinOp, a: &ast::Expr, b: &ast::Expr) -> Option<bool> {
        self.facts()?.compare(n, op, a, b)
    }

    fn narrow(&self, n: &mut Narrowing, cond: &ast::Expr, holds: bool, region: Span) {
        if let Some(ide) = self.facts() {
            ide.narrow(n, cond, holds, region);
        }
    }

    fn narrow_case(&self, n: &mut Narrowing, value: &ast::Expr, case: &ast::Case, body: Span) {
        if let Some(ide) = self.facts() {
            ide.narrow_case(n, value, case, body);
        }
    }

    fn body_walked(&mut self, body: Span, mut dead: Vec<Span>) {
        let Some(ide) = self.facts_mut() else {
            return;
        };

        dead.sort_by_key(|s| (s.start, s.end));
        dead.dedup();
        ide.note_body_walk(body, &dead);
    }
}

/// Drops one recorded error equal to each of `gone` (the same span and message), the oldest
/// first.
fn forget_errors_like(facts: &mut IdeFacts, gone: &[Diagnostic]) {
    for error in gone {
        if let Some(at) = facts
            .errors
            .iter()
            .position(|e| e.span == error.span && e.message == error.message)
        {
            facts.errors.remove(at);
            facts.error_removals.push(at, 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(at: u32) -> Diagnostic {
        let span = Span {
            file: FileId(0),
            start: at,
            end: at + 1,
        };

        Diagnostic::new(Code::CallMismatch, span, "does not match")
    }

    /// A body that fails several attempts before it lowers leaves none of its attempts' errors.
    #[test]
    fn a_body_that_fails_twice_and_then_lowers_keeps_no_error() {
        let mut editor = Editor::default();
        let body = ProcId(7);

        editor.record(IdeFacts::default());

        for _ in 0..2 {
            let mark = editor.error_mark();

            editor.error(&error(3));
            editor.error(&error(9));
            editor.body_failed(body, mark);
        }

        editor.body_lowered(body);
        assert_eq!(editor.error_mark().len, 0);
    }

    /// The errors of a body that is still failing are those of its last attempt only.
    #[test]
    fn a_body_that_fails_again_keeps_the_errors_of_its_last_attempt() {
        let mut editor = Editor::default();
        let body = ProcId(7);

        editor.record(IdeFacts::default());

        for _ in 0..3 {
            let mark = editor.error_mark();

            editor.error(&error(3));
            editor.body_failed(body, mark);
        }

        assert_eq!(editor.error_mark().len, 1);
    }

    /// A declaration retried while a body is checked takes its earlier error out of the list
    /// and records it again. That moves the body's errors, which must still all count as the
    /// attempt's.
    #[test]
    fn a_declaration_retried_during_an_attempt_leaves_none_of_the_attempts_errors() {
        let mut editor = Editor::default();
        let body = ProcId(7);
        let declaration = crate::sema::scope::EntityId(3);

        editor.record(IdeFacts::default());
        editor.entity_failed(declaration, &error(1));

        let mark = editor.error_mark();

        editor.error(&error(3));
        editor.entity_retrying(declaration);
        editor.entity_failed(declaration, &error(1));
        editor.error(&error(9));
        editor.body_failed(body, mark);
        editor.body_lowered(body);

        // Only the declaration's own error is left.
        let errors = &editor.facts().unwrap().errors;

        assert!(errors.iter().all(|e| e.span.start == 1));
    }
}
