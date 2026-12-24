//! Moving the spans of one edited file to the file's text now.
//!
//! `Compiler::ide_replace_body` leaves every span of a file at the offset it had in the text the
//! compile read, and puts each new body in a segment of its own. A reader that only places spans
//! through a map of those edits can use the compile as it is. Every other reader needs the file
//! as a fresh compile of its text leaves it: `ide_rebase_file` rewrites its spans once, through a
//! map from the old offsets to the new ones, so each reader works unchanged afterwards.
//!
//! What is rewritten: the file's syntax tree (in place, through `ast::relocate::Relocator`; the
//! tree is this compile's own, see `IdeFacts::trees`), every syntax node and owned copy of one the
//! compiler holds, the spans of procedures, entities, scopes, types and warnings, and every fact
//! family (`IdeFacts::rebase`, beside `IdeFacts::retract`). A family or table left out keeps old
//! offsets: `ide_facts_golden::rebasing_matches_a_fresh_compile` compares the digest, which shows
//! spans as offsets, with a fresh compile's, and a span of a replaced body left behind names a
//! segment whose text is gone.
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use crate::ast;
use crate::ast::relocate::{Relocator, SpanMap};
use crate::diagnostics::Diagnostic;
use crate::fxhash::{HashMap, HashSet};
use crate::sema::Compiler;
use crate::sema::scope::{EntityKind, UsingEntry};
use crate::sema::value::ProcId;
use crate::sema::{ProcTypeParams, procs::Signature};
use crate::source::{FileId, Span};

pub(crate) mod runs;

/// Why a file's spans could not be moved; the caller checks the program again instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RebaseRefused {
    /// The compile records no editor facts, or did not keep the file's tree (it is not an open
    /// document, or another compile shares the tree).
    NoTree,
    /// Some span has no place in the text now (a debug build asserts there is none).
    Lost,
}

/// Where each span of the edited file and its segments is in the text now.
pub(crate) struct Rebase<'a> {
    /// The edited file.
    file: FileId,
    /// It and the segments of its replaced bodies.
    of: HashSet<FileId>,
    /// The offset in the text now of an offset of one of `of`, `None` when the text there was
    /// replaced since.
    to_doc: &'a dyn Fn(FileId, u32) -> Option<u32>,
    /// The old texts of `of`, to recognize a fact that keeps a text with an offset into it.
    texts: Vec<(Arc<str>, FileId)>,
    /// The text now.
    pub(crate) text: Arc<str>,
    /// How the program spells the edited file's path (`paths::program_path`), which is how a note
    /// names the file it is in.
    path: Arc<str>,
    /// The line tables of the old text and of the text now, for moving the place of a note.
    note_lines: Option<(crate::source::LineIndex, crate::source::LineIndex)>,
    /// Spans of `of` with no place in the text now: what a replaced body held that nothing took
    /// back. A debug build asserts there are none.
    pub(crate) lost: usize,
    /// The first of them, for the assertion's message.
    first_lost: Option<Span>,
    /// Whether the spans being moved may be a replaced body's left unreachable in a table: the
    /// compiler keeps the entities, scopes and types a body made after the body is replaced.
    /// Such a span in replaced text becomes `Span::NONE` instead of counting as lost, so it
    /// claims no place in the text now. The syntax tree, the procedures and the facts are
    /// moved with this off.
    stale: Rc<Cell<bool>>,
    /// Set when a stale span became `Span::NONE`, for a table to drop what it was the key of.
    dropped: bool,
    /// Walk everything and change nothing, only counting in `changed`: what a debug build
    /// compares a rebase that reads only the items of the file with.
    probe: bool,
    /// How many spans moved, or would have.
    changed: usize,
}

impl Rebase<'_> {
    /// The edited file.
    pub(crate) fn file(&self) -> FileId {
        self.file
    }

    /// Whether `file` is the edited file or one of its segments.
    pub(crate) fn is_of(&self, file: FileId) -> bool {
        self.of.contains(&file)
    }

    /// Whether the items of `file` (`None`: of no one file) are read: those of the edited file
    /// and its segments, or every one in a probe.
    pub(crate) fn takes(&self, file: Option<FileId>) -> bool {
        self.probe || file.is_some_and(|file| self.of.contains(&file))
    }

    /// Whether this walk only counts (see `probe`).
    pub(crate) fn probing(&self) -> bool {
        self.probe
    }

    /// Move `span` to the text now; other files' spans stay. See `stale` for a span in text
    /// replaced since.
    pub(crate) fn span(&mut self, span: &mut Span) {
        if !self.of.contains(&span.file) {
            return;
        }

        let new = match (
            (self.to_doc)(span.file, span.start),
            (self.to_doc)(span.file, span.end),
        ) {
            (Some(start), Some(end)) => Span {
                file: self.file,
                start,
                end,
            },
            _ if self.stale.get() => Span::NONE,
            _ => {
                if !self.probe {
                    self.lost += 1;
                    self.first_lost.get_or_insert(*span);
                }

                return;
            }
        };

        if new == *span {
            return;
        }

        self.changed += 1;

        if !self.probe {
            self.dropped |= new == Span::NONE;
            *span = new;
        }
    }

    /// The file a fact that keeps a text with an offset into it (a note reader) is about.
    pub(crate) fn text_file(&self, text: &Arc<str>) -> Option<FileId> {
        self.texts
            .iter()
            .find(|(t, _)| Arc::ptr_eq(t, text))
            .map(|(_, f)| *f)
    }

    /// Move the place of a note written in the edited file (line and column, which name a
    /// position in the text the compile read) to where the text now has it.
    pub(crate) fn note_place(&mut self, place: &mut crate::interp::note_watch::NotePlace) {
        if self.probe || *place.path != *self.path {
            return;
        }

        let Some((old, _)) = self.texts.iter().find(|(_, id)| *id == self.file) else {
            return;
        };
        let old = old.clone();
        let (before, after) = self.note_lines.get_or_insert_with(|| {
            (
                crate::source::LineIndex::new(&old),
                crate::source::LineIndex::new(&self.text),
            )
        });
        let file = self.file;
        let to_doc = self.to_doc;
        let moved = |(line, col): (u32, u32)| {
            let index = (line.max(1) as usize - 1).min(before.line_count() - 1);
            let start = before.line_range(index).map_or(0, |r| r.0);
            let at = (start + col.max(1) as usize - 1).min(old.len());
            let now = to_doc(file, at as u32)? as usize;
            let (line, col) = after.line_byte_col(now.min(self.text.len()));

            Some((line as u32, col as u32))
        };

        if let (Some(start), Some(end)) = (moved(place.start), moved(place.end)) {
            place.start = start;
            place.end = end;
        }
    }

    /// The offset in the text now of `offset` of `file`, one of `of`.
    pub(crate) fn offset(&mut self, file: FileId, offset: u32) -> u32 {
        (self.to_doc)(file, offset).unwrap_or_else(|| {
            self.lost += 1;
            offset
        })
    }
}

/// A rebase as the relocator's map; procedure literals the tree still holds for replaced
/// bodies become the procedures' current ones.
struct TreeMap<'r, 'a> {
    rebase: &'r mut Rebase<'a>,
    /// The current literal of each replaced procedure, by its header (shared with the old one).
    current: HashMap<*const ast::ProcHeader, Arc<ast::ProcLit>>,
}

impl SpanMap for TreeMap<'_, '_> {
    fn span(&mut self, span: &mut Span) {
        self.rebase.span(span);
    }

    fn proc_lit(&mut self, lit: &mut Arc<ast::ProcLit>) {
        if let Some(now) = self.current.get(&Arc::as_ptr(&lit.header))
            && !Arc::ptr_eq(now, lit)
        {
            *lit = now.clone();
        }
    }
}

/// Something holding spans that a rebase rewrites.
pub(crate) trait Respan {
    fn respan(&mut self, r: &mut Rebase<'_>);
}

macro_rules! no_spans {
    ($($t:ty),* $(,)?) => {
        $(impl Respan for $t {
            fn respan(&mut self, _: &mut Rebase<'_>) {}
        })*
    };
}

no_spans!(
    (),
    bool,
    u32,
    u64,
    usize,
    String,
    crate::types::TypeId,
    crate::types::StructId,
    crate::sema::scope::EntityId,
    crate::sema::scope::ScopeId,
    crate::sema::value::ProcId,
    crate::intern::Sym,
    super::owned::Owner,
    super::facts::IdeExprFact,
    super::facts::IdeCast,
    super::facts::IdeOperatorHome,
    super::facts::IdeFieldSite,
    super::facts::IdeReceiver,
    super::facts::LoopHint,
    super::meta::IdeExpansionKind,
    super::values::AInfo,
    &'static str,
);

impl Respan for super::facts::ReceiverSet {
    fn respan(&mut self, _: &mut Rebase<'_>) {
    }
}

impl Respan for Span {
    fn respan(&mut self, r: &mut Rebase<'_>) {
        r.span(self);
    }
}

impl<T: Respan> Respan for Option<T> {
    fn respan(&mut self, r: &mut Rebase<'_>) {
        if let Some(t) = self {
            t.respan(r);
        }
    }
}

impl<T: Respan> Respan for Vec<T> {
    fn respan(&mut self, r: &mut Rebase<'_>) {
        for t in self {
            t.respan(r);
        }
    }
}

impl<A: Respan, B: Respan> Respan for (A, B) {
    fn respan(&mut self, r: &mut Rebase<'_>) {
        self.0.respan(r);
        self.1.respan(r);
    }
}

impl<A: Respan, B: Respan, C: Respan> Respan for (A, B, C) {
    fn respan(&mut self, r: &mut Rebase<'_>) {
        self.0.respan(r);
        self.1.respan(r);
        self.2.respan(r);
    }
}

impl Respan for Diagnostic {
    fn respan(&mut self, r: &mut Rebase<'_>) {
        self.spans_mut(&mut |span| r.span(span));
    }
}

impl Respan for super::facts::IdeRef {
    fn respan(&mut self, r: &mut Rebase<'_>) {
        r.span(&mut self.span);
    }
}

impl Respan for super::meta::IdeCall {
    fn respan(&mut self, r: &mut Rebase<'_>) {
        r.span(&mut self.span);

        for arg in &mut self.args {
            r.span(&mut arg.span);
        }
    }
}

impl Respan for super::meta::IdeExpansion {
    fn respan(&mut self, r: &mut Rebase<'_>) {
        r.span(&mut self.span);
    }
}

impl Respan for super::meta::IdeInterpolation {
    fn respan(&mut self, r: &mut Rebase<'_>) {
        r.span(&mut self.string);
    }
}

impl Respan for super::polymorphs::IdePolymorph {
    fn respan(&mut self, r: &mut Rebase<'_>) {
        r.span(&mut self.span);
    }
}

impl Respan for super::note_readers::NoteReader {
    fn respan(&mut self, r: &mut Rebase<'_>) {
        r.note_place(&mut self.note);

        if let Some(file) = r.text_file(&self.text)
            && !r.probing()
        {
            self.offset = r.offset(file, self.offset);
            self.text = r.text.clone();
        }
    }
}

impl super::lifetimes::LifetimeBody {
    /// Every span the events and source ranges hold.
    fn spans_mut(&mut self, f: &mut dyn FnMut(&mut Span)) {
        use super::lifetimes::LifetimeEvent as E;

        for block in &mut self.blocks {
            for event in &mut block.events {
                match event {
                    E::Expression {
                        span, ..
                    }
                    | E::Parameter {
                        span, ..
                    }
                    | E::Use {
                        span, ..
                    }
                    | E::Address {
                        span, ..
                    }
                    | E::Initialize {
                        span, ..
                    }
                    | E::Store {
                        span, ..
                    }
                    | E::Load {
                        span, ..
                    }
                    | E::Borrow {
                        span, ..
                    }
                    | E::Offset {
                        span, ..
                    }
                    | E::View {
                        span, ..
                    }
                    | E::Iteration {
                        span, ..
                    }
                    | E::ReadMemory {
                        span, ..
                    }
                    | E::Return {
                        span, ..
                    }
                    | E::Local {
                        span, ..
                    }
                    | E::ScopeEnd {
                        span, ..
                    }
                    | E::BoxAny {
                        span, ..
                    }
                    | E::StatementEnd {
                        span, ..
                    }
                    | E::Procedure {
                        span, ..
                    }
                    | E::Branch {
                        span, ..
                    }
                    | E::Grow {
                        span, ..
                    }
                    | E::StaticChoice {
                        span, ..
                    }
                    | E::Field {
                        span, ..
                    } => f(span),
                    E::Call {
                        span,
                        args,
                        ..
                    }
                    | E::IndirectCall {
                        span,
                        args,
                        ..
                    } => {
                        f(span);

                        for arg in args {
                            f(&mut arg.span);
                        }
                    }
                    E::Expansion {
                        site,
                        output,
                        ..
                    } => {
                        f(site);
                        output.iter_mut().for_each(&mut *f);
                    }
                    E::Cleanup {
                        exit,
                        deferred,
                    } => {
                        f(exit);

                        if let Some(deferred) = deferred {
                            f(deferred);
                        }
                    }
                    // The header a call contract names moves with the syntax (`facts_syntax`);
                    // the others hold no place in the source.
                    E::CallContract {
                        ..
                    }
                    | E::EmptyDescriptor {
                        ..
                    }
                    | E::ContextSet {
                        ..
                    }
                    | E::ContextRead {
                        ..
                    }
                    | E::ContextAlias {
                        ..
                    }
                    | E::Copy {
                        ..
                    }
                    | E::IntegerBinary {
                        ..
                    }
                    | E::Index {
                        ..
                    }
                    | E::Indirect {
                        ..
                    }
                    | E::Barrier => {}
                }
            }
        }

        for range in &mut self.source_ranges {
            f(&mut range.site);
        }
    }

    /// The files whose spans it holds, its syntax's and those of the declarations its calls
    /// name included: what a rebase of another file need not read it for.
    pub(crate) fn held_files(&mut self) -> Box<[FileId]> {
        use super::lifetimes::LifetimeEvent as E;

        let mut files = vec![self.syntax.header.span.file];

        for event in self.blocks.iter().flat_map(|b| &b.events) {
            if let E::CallContract {
                declaration, ..
            } = event
            {
                files.push(declaration.span.file);
            }
        }

        self.spans_mut(&mut |span| files.push(span.file));
        files.sort_unstable();
        files.dedup();
        files.into()
    }
}

impl Respan for super::lifetimes::LifetimeBody {
    fn respan(&mut self, r: &mut Rebase<'_>) {
        self.spans_mut(&mut |span| r.span(span));

        if !r.probing() && self.files.iter().any(|&f| r.is_of(f)) {
            let mut files: Vec<FileId> = self
                .files
                .iter()
                .copied()
                .filter(|&f| !r.is_of(f))
                .collect();

            files.push(r.file());
            files.sort_unstable();
            self.files = files.into();
        }
    }
}

impl Compiler {
    /// Move every span of `file` and of the segments its replaced bodies live in (see
    /// `ide_replace_body`) to `text`, the file's text now: `to_doc` gives the offset in `text` of
    /// an offset of one of them, `None` where the text was replaced since. Afterwards the compile
    /// reads as a fresh compile of `text` would: `text` is the file's text, its segments are gone
    /// and no span names them, and offsets of the file are offsets of `text`.
    ///
    /// Costs a walk over the file's tree and over the compiler's tables, not a check.
    pub fn ide_rebase_file(
        &mut self,
        file: FileId,
        text: Arc<str>,
        to_doc: &dyn Fn(FileId, u32) -> Option<u32>,
    ) -> Result<(), RebaseRefused> {
        let mark = self.ide_index_mark(None);
        let Some(mut tree) = self
            .ed
            .facts_mut()
            .and_then(|facts| facts.trees.remove(&file))
        else {
            return Err(RebaseRefused::NoTree);
        };

        // Another compile shares the tree: it cannot be edited in place.
        if Arc::get_mut(&mut tree).is_none() {
            if let Some(facts) = self.ed.facts_mut() {
                facts.trees.insert(file, tree);
            }

            return Err(RebaseRefused::NoTree);
        }

        let segments: Vec<FileId> = (0..self.src.sources.len() as u32)
            .map(FileId)
            .filter(|&id| {
                self.src
                    .sources
                    .get(id)
                    .segment_of()
                    .is_some_and(|s| s.of == file)
            })
            .collect();
        let of: HashSet<FileId> = std::iter::once(file)
            .chain(segments.iter().copied())
            .collect();
        let texts = of
            .iter()
            .map(|&id| (self.src.sources.get(id).text.clone(), id))
            .collect();
        let mut rebase = Rebase {
            file,
            of,
            to_doc,
            texts,
            text: text.clone(),
            path: crate::paths::program_path(&self.src.sources.get(file).path.to_string()).into(),
            note_lines: None,
            lost: 0,
            first_lost: None,
            stale: Rc::default(),
            dropped: false,
            probe: false,
            changed: 0,
        };

        // What walking every item would move, to check that reading the file's alone finds all
        // of it.
        #[cfg(debug_assertions)]
        let everything = {
            rebase.probe = true;
            self.rebase_walk(&mut tree, &mut rebase);
            rebase.probe = false;
            std::mem::take(&mut rebase.changed)
        };

        self.rebase_walk(&mut tree, &mut rebase);

        #[cfg(debug_assertions)]
        assert_eq!(
            rebase.changed, everything,
            "a rebase of {file:?} missed spans of the file that items of other files hold"
        );

        debug_assert_eq!(
            rebase.lost, 0,
            "spans of {file:?} with no place in its text now, the first {:?}",
            rebase.first_lost
        );

        if rebase.lost != 0 {
            return Err(RebaseRefused::Lost);
        }

        self.ct.located = std::mem::take(&mut self.ct.located)
            .into_iter()
            .filter_map(|span| {
                if !rebase.is_of(span.file) {
                    return Some(span);
                }

                Some(Span {
                    file,
                    start: to_doc(span.file, span.start)?,
                    end: to_doc(span.file, span.end)?,
                })
            })
            .collect();
        self.relabel_rebase_runs(&|f| rebase.is_of(f), file);

        self.src.sources.replace_text(file, text);

        // A span a walk missed, left in a segment, now reads an empty text, so a test that
        // compares answers finds it.
        for &segment in &segments {
            self.src.sources.retire_segment(segment);
        }

        if let Some(facts) = self.ed.facts_mut() {
            facts.trees.insert(file, tree);
        }

        // A retired segment is a document of its own: what the index held of it is out of date.
        self.ide_index_follow(mark, std::iter::once(file).chain(segments));
        Ok(())
    }

    /// Moves the file's spans in its tree, the compiler's tables and the facts, reading the
    /// items the file's runs name (every item in a probe).
    fn rebase_walk(&mut self, tree: &mut Arc<crate::parser::SharedParse>, rebase: &mut Rebase) {
        let ids = self.rebase_ids(&|f| rebase.takes(Some(f)));

        rebase.stale.set(false);
        self.rebase_syntax(tree, rebase, &ids);
        self.rebase_tables(rebase, &ids);
        rebase.stale.set(false);

        if let Some(facts) = self.ed.facts_mut() {
            facts.rebase(rebase);
        }
    }

    /// The file's tree, and every syntax node and copy of one the compiler holds of the file.
    fn rebase_syntax(
        &mut self,
        tree: &mut Arc<crate::parser::SharedParse>,
        rebase: &mut Rebase,
        ids: &runs::RebaseIds,
    ) {
        let file = rebase.file;
        let probe = rebase.probe;
        let of = rebase.of.clone();
        let ours = |span: Span| of.contains(&span.file);
        // The procedures whose bodies were replaced: their literals are new, the tree's old.
        let current = ids
            .procs
            .iter()
            .map(|&id| &self.pr.procs[id])
            .filter(|p| {
                p.lit
                    .body_span()
                    .is_some_and(|span| span.file != file && ours(span))
            })
            .map(|p| (Arc::as_ptr(&p.lit.header), p.lit.clone()))
            .collect();
        let stale = rebase.stale.clone();
        let mut map = TreeMap {
            rebase,
            current,
        };
        // SAFETY: the tree is this compile's alone (`Arc::get_mut` succeeded on its root, and an
        // open document is parsed for one compile, see `IdeFacts::trees`). Every other node given
        // to the relocator has a span in the edited file or its segments, so it is a node of that
        // tree, of a replaced body or a copy of one, all held by this compiler alone; no
        // reference into any of them is alive while the relocator runs.
        #[allow(unsafe_code)]
        let mut r = unsafe { Relocator::new(&mut map) };
        let parse = Arc::get_mut(tree).expect("invariant: checked by the caller");

        r.file(&mut parse.file);

        for diagnostic in &mut parse.diagnostics {
            diagnostic.spans_mut(&mut |span| r.span(span));
        }

        for &id in &ids.procs {
            let info = &mut self.pr.procs[id];
            // A procedure an edit took out is left in the table, its text replaced.
            let gone = self
                .ed
                .facts()
                .is_some_and(|facts| facts.gone.contains(&ProcId(id as u32)));
            let before = stale.replace(gone);

            if ours(info.lit.header.span) {
                r.proc_lit(&info.lit);
            }

            r.span(&mut info.span);

            if let Some(sig) = &mut info.sig
                && sig_touches(sig, &ours)
            {
                signature(Arc::make_mut(sig), &mut r, &ours);
            }

            stale.set(before);
        }

        if let Some(facts) = self.ed.facts_mut() {
            facts_syntax(facts, &self.pr.procs, &mut r, &ours);
        }

        // What replaced bodies made stays in the compiler's tables.
        stale.set(true);

        namespace_syntax(
            &mut self.ns,
            &mut r,
            &ours,
            ids,
            (!probe).then_some((file, &of)),
        );

        for (expr, _) in &mut self.ct.top_level_runs {
            if ours(expr.span) {
                r.expr(expr);
            }
        }

        for notes in self.pr.proc_decl_notes.values_mut() {
            if notes.iter().any(|n| ours(n.span)) {
                r.notes(notes);
            }
        }

        type_syntax(&mut self.ty, &mut r, &ours, ids);
        self.ty.rebase_private(&mut r, &ours);
        self.pr.rebase_private(&mut r, &ours);

        for warning in &mut self.diag.warnings {
            warning.spans_mut(&mut |span| r.span(span));
        }

        for error in &mut self.diag.deferred_errors {
            error.spans_mut(&mut |span| r.span(span));
        }

        for run in &mut self.meta.perf.runs {
            r.span(&mut run.span);
        }
    }

    /// Tables keyed or valued by spans, outside the syntax.
    fn rebase_tables(&mut self, r: &mut Rebase, ids: &runs::RebaseIds) {
        r.stale.set(true);

        for &id in &ids.entities {
            r.span(&mut self.ns.entities[id].span);
        }

        for &id in &ids.scopes {
            let scope = &mut self.ns.scopes[id];

            for (_, site) in &mut scope.using_sites {
                r.span(site);
            }
        }

        // Where each `#insert`ed text was written.
        for site in self.src.insert_sites.values_mut() {
            r.span(site);
        }

        rekey_set(&mut self.pr.interpolated, r);
        rekey_set(&mut self.pr.ifx_operands, r);

        for span in self.pr.first_arguments.values_mut() {
            r.span(span);
        }

        if let Some((span, ..)) = &mut self.pr.last_call_must {
            r.span(span);
        }

        for (_, failure) in self.pr.lenient_failures.values_mut() {
            failure.respan(r);
        }
    }
}

/// Whether a signature holds a span of the rebased file.
fn sig_touches(sig: &Signature, ours: &dyn Fn(Span) -> bool) -> bool {
    sig.params.iter().any(|p| {
        ours(p.span)
            || p.default.as_ref().is_some_and(|d| ours(d.span))
            || p.using_filter
                .as_ref()
                .and_then(filter_span)
                .is_some_and(ours)
            || p.callable
                .as_deref()
                .is_some_and(|c| callable_touches(c, ours))
    }) || sig
        .return_callables
        .iter()
        .flatten()
        .any(|c| callable_touches(c, ours))
}

/// Whether a procedure type's parameters hold a span of the rebased file.
fn callable_touches(params: &ProcTypeParams, ours: &dyn Fn(Span) -> bool) -> bool {
    params.declaration.as_ref().is_some_and(|d| ours(d.span))
        || params.names.iter().flatten().any(|n| ours(n.span))
        || params.defaults.iter().flatten().any(|d| ours(d.span))
        || params
            .returns
            .iter()
            .flatten()
            .any(|c| callable_touches(c, ours))
}

/// Where a `using` filter is written, when it names anything.
pub(crate) fn filter_span(filter: &ast::UsingFilter) -> Option<Span> {
    match filter {
        ast::UsingFilter::None => None,
        ast::UsingFilter::Only(names) | ast::UsingFilter::Except(names) => {
            names.first().map(|n| n.span)
        }
        ast::UsingFilter::Map(pairs) => pairs.first().map(|(from, _)| from.span),
        ast::UsingFilter::Computed {
            expr, ..
        } => Some(expr.span),
    }
}

/// A filter shared between tables: rewritten as a copy of its own.
pub(crate) fn shared_filter(
    filter: &mut Arc<ast::UsingFilter>,
    r: &mut Relocator,
    ours: &dyn Fn(Span) -> bool,
) {
    if filter_span(filter).is_some_and(ours) {
        r.filter(Arc::make_mut(filter));
    }
}

fn using_entry(entry: &mut UsingEntry, r: &mut Relocator, ours: &dyn Fn(Span) -> bool) {
    match entry {
        UsingEntry::Place {
            ..
        }
        | UsingEntry::Type(_) => {}
        UsingEntry::Module(_, filter) => {
            if let Some(filter) = filter {
                shared_filter(filter, r, ours);
            }
        }
        UsingEntry::Filtered(inner, filter) => {
            using_entry(inner, r, ours);
            shared_filter(filter, r, ours);
        }
    }
}

/// The declared names and defaults of a procedure type's parameters.
/// The syntax the namespaces hold of the file: declarations and imports of entities, what
/// scopes and modules import, use and have pending, `#add_context`, pokes and program
/// parameter settings. With `segments`, the edited file and it with its segments, a segment's
/// scopes become the file's.
fn namespace_syntax(
    ns: &mut crate::sema::Namespaces,
    r: &mut Relocator,
    ours: &dyn Fn(Span) -> bool,
    ids: &runs::RebaseIds,
    segments: Option<(FileId, &HashSet<FileId>)>,
) {
    for &id in &ids.entities {
        match &ns.entities[id].kind {
            EntityKind::Decl {
                decl, ..
            } if ours(decl.span) => r.decl(decl),
            EntityKind::Import(import) if ours(import.span) => r.import(import),
            _ => {}
        }
    }

    for &id in &ids.scopes {
        let scope = &mut ns.scopes[id];

        if let Some((file, of)) = segments
            && scope.file.is_some_and(|f| f != file && of.contains(&f))
        {
            scope.file = Some(file);
        }

        for entry in &mut scope.imports {
            if ours(entry.import.span) {
                r.import(&entry.import);
            }

            if filter_span(&entry.filter).is_some_and(ours) {
                r.filter(&mut entry.filter);
            }
        }

        for pending in &mut scope.pending {
            if ours(pending.stmt.span) {
                r.stmt(&mut pending.stmt);
            }
        }

        for entry in &mut scope.usings {
            using_entry(entry, r, ours);
        }
    }

    for module in &mut ns.modules {
        r.span(&mut module.argument_span);

        for import in &module.argument_imports {
            if ours(import.span) {
                r.import(import);
            }
        }

        for entry in &mut module.exported_usings {
            using_entry(entry, r, ours);
        }

        for using in &mut module.using_modules {
            if let Some(filter) = &mut using.filter {
                shared_filter(filter, r, ours);
            }
        }
    }

    for (decl, _) in &ns.add_contexts {
        if ours(decl.span) {
            r.decl(decl);
        }
    }

    for (expr, ..) in &mut ns.pokes {
        if ours(expr.span) {
            r.expr(expr);
        }
    }

    for (_, _, expr, _) in &mut ns.program_param_settings {
        if ours(expr.span) {
            r.expr(expr);
        }
    }
}

/// The syntax the type tables hold of the file: struct sources and polymorphic structs,
/// member aliases, struct and enum spans, field spans and notes, and nominal origins.
fn type_syntax(
    ty: &mut crate::sema::TypeState,
    r: &mut Relocator,
    ours: &dyn Fn(Span) -> bool,
    ids: &runs::RebaseIds,
) {
    for source in ty.struct_asts.values_mut() {
        if ours(source.lit.span) {
            r.struct_lit(&source.lit);
        }

        for (decl, _) in &source.extra {
            if ours(decl.span) {
                r.decl(decl);
            }
        }

        for (init, _) in &mut source.inits {
            if let Some(init) = init
                && ours(init.span)
            {
                r.expr(init);
            }
        }

        for (stmt, _) in &mut source.overrides {
            if ours(stmt.span) {
                r.stmt(stmt);
            }
        }
    }

    for poly in &ty.poly_structs {
        if ours(poly.lit.span) {
            r.struct_lit(&poly.lit);
        }
    }

    for aliases in ty.member_aliases.values_mut() {
        for alias in aliases {
            if filter_span(&alias.filter).is_some_and(ours) {
                r.filter(&mut alias.filter);
            }
        }
    }

    let types = &mut ty.types;

    for &id in &ids.structs {
        let info = &mut types.structs[id];

        r.span(&mut info.span);

        if info.fields.iter().any(|f| ours(f.span)) {
            let mut fields = info.fields.to_vec();

            for field in &mut fields {
                r.span(&mut field.span);
                r.notes(&mut field.notes);
            }

            info.fields = fields.into();
        }
    }

    for &id in &ids.enums {
        r.span(&mut types.enums[id].span);
    }

    for (span, _) in ty.nominal_origins.values_mut() {
        r.span(span);
    }
}

/// The syntax a signature holds of the file: its parameters' spans, defaults, `using`
/// filters and procedure-typed parameters and results.
fn signature(sig: &mut Signature, r: &mut Relocator, ours: &dyn Fn(Span) -> bool) {
    for param in &mut sig.params {
        r.span(&mut param.span);

        if let Some(default) = &mut param.default
            && ours(default.span)
        {
            r.expr(default);
        }

        if let Some(filter) = &mut param.using_filter
            && filter_span(filter).is_some_and(ours)
        {
            r.filter(filter);
        }

        if let Some(callable) = &mut param.callable {
            callable_params(callable, r, ours);
        }
    }

    for callable in sig.return_callables.iter_mut().flatten() {
        callable_params(callable, r, ours);
    }
}

/// The syntax the facts hold: the literals of failed bodies and of lifetime bodies, and the
/// headers their call contracts name. A failure kept for a literal the procedure no longer has
/// is never read again (`ide_lenient_failure` compares them): a replaced body's is dropped.
fn facts_syntax(
    facts: &mut super::IdeFacts,
    procs: &[crate::sema::procs::ProcInfo],
    r: &mut Relocator,
    ours: &dyn Fn(Span) -> bool,
) {
    facts
        .failed_body_lits
        .retain(|id, lit| Arc::ptr_eq(lit, &procs[id.0 as usize].lit));

    for lit in facts.failed_body_lits.values() {
        if ours(lit.header.span) {
            r.proc_lit(lit);
        }
    }

    let holding = facts.lifetime_bodies_holding(|file| {
        ours(Span {
            file,
            ..Span::NONE
        })
    });

    for body in holding
        .iter()
        .filter_map(|id| facts.lifetime_bodies.get(id))
    {
        if ours(body.syntax.header.span) {
            r.proc_lit(&body.syntax);
        }

        for event in body.blocks.iter().flat_map(|b| &b.events) {
            if let super::lifetimes::LifetimeEvent::CallContract {
                declaration, ..
            } = event
                && ours(declaration.span)
            {
                r.header(declaration);
            }
        }
    }
}

pub(crate) fn callable_params(
    params: &mut Arc<ProcTypeParams>,
    r: &mut Relocator,
    ours: &dyn Fn(Span) -> bool,
) {
    if !callable_touches(params, ours) {
        return;
    }

    let params = Arc::make_mut(params);

    if let Some(declaration) = &params.declaration
        && ours(declaration.span)
    {
        r.header(declaration);
    }

    for name in params.names.iter_mut().flatten() {
        r.ident(name);
    }

    for default in params.defaults.iter_mut().flatten() {
        if ours(default.span) {
            r.expr(default);
        }
    }

    for callable in params.returns.iter_mut().flatten() {
        callable_params(callable, r, ours);
    }
}

/// Move `key` (a span or something holding spans); whether it changed.
pub(crate) fn rekey<K: Respan + Copy + PartialEq>(r: &mut Rebase<'_>, key: &mut K) -> bool {
    let old = *key;

    key.respan(r);
    *key != old
}

/// Move the key of a fact family (`Contributions`, `OwnedSet`): whether it moved, `None` when
/// it lies in text replaced since. Retracting a replaced body takes back what the body
/// recorded; a fact another owner recorded there (a query evaluated under `Top`) goes with the
/// text. The values are moved strictly.
pub(crate) fn rekey_fact<K: Respan + Copy + PartialEq>(
    r: &mut Rebase<'_>,
    key: &mut K,
) -> Option<bool> {
    let stale = r.stale.replace(true);

    r.dropped = false;
    let changed = rekey(r, key);

    r.stale.set(stale);

    (!r.dropped).then_some(changed)
}

/// Move the keys and values of `map`; `value` rewrites a value. These tables have no owners
/// to take back what a replaced body recorded: an entry whose key lies in text replaced since
/// is dropped.
pub(crate) fn rekey_map<K: Respan + Copy + Eq + std::hash::Hash, V>(
    map: &mut HashMap<K, V>,
    r: &mut Rebase<'_>,
    mut value: impl FnMut(&mut V, &mut Rebase<'_>),
) {
    let moved: Vec<(K, Option<K>)> = map
        .keys()
        .filter_map(|k| {
            let mut new = *k;

            match rekey_fact(r, &mut new) {
                None => Some((*k, None)),
                Some(true) => Some((*k, Some(new))),
                Some(false) => None,
            }
        })
        .collect();
    let entries: Vec<(K, V)> = moved
        .into_iter()
        .filter_map(|(old, new)| {
            let v = map.remove(&old)?;

            Some((new?, v))
        })
        .collect();

    for (new, v) in entries {
        let clash = map.insert(new, v);

        debug_assert!(clash.is_none(), "two keys became one");
    }

    for v in map.values_mut() {
        value(v, r);
    }
}

/// Move the members of `set`, dropping those in text replaced since (see `rekey_map`).
pub(crate) fn rekey_set<K: Respan + Copy + Eq + std::hash::Hash>(
    set: &mut HashSet<K>,
    r: &mut Rebase<'_>,
) {
    let members: Vec<K> = set.drain().collect();

    for mut k in members {
        if rekey_fact(r, &mut k).is_some() {
            let clash = !set.insert(k);

            debug_assert!(!clash, "two keys became one");
        }
    }
}
