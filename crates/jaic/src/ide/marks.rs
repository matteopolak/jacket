//! What the rules `jaic` owns read of a compile, kept without the editor's recording: which
//! names were used, which locals a file declares, where a procedure is named. A compile
//! that runs none of those rules sets none of it up.
//!
//! The marks only ever concern the sources outside the standard library, since nothing is
//! reported about the rest.
use std::cell::{Cell, OnceCell, RefCell};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use crate::fxhash::{HashMap, HashSet};
use crate::sema::procs::BodyState;
use crate::sema::scope::{EntityId, EntityKind, EntityState, Resolved};
use crate::sema::{Compiler, ProcId, Value};
use crate::source::{FileId, SourcePath, Span};

const RECENT: usize = 64;

/// What a compile has kept in its marks; see `Compiler::marked_counts`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MarkCounts {
    pub mentioned: usize,
}

/// A file lexed with its comments.
pub struct Lexed {
    pub tokens: crate::lexer::TokenList,
    pub comments: Vec<crate::lexer::Comment>,
}

impl Lexed {
    /// Lexes `text` with its comments and parses it from those tokens. `None` when the text does
    /// not lex cleanly (the ordinary parse says why).
    pub(crate) fn parse(
        file: FileId,
        text: &str,
    ) -> Option<(
        Result<crate::ast::File, crate::diagnostics::Diagnostic>,
        Lexed,
    )> {
        let (tokens, comments, errors) = crate::lexer::lex_with_trivia(file, text);

        if !errors.is_empty() {
            return None;
        }

        let (parsed, tokens) = crate::parser::parse_tokens(file, text, tokens);

        Some((
            parsed,
            Lexed {
                tokens,
                comments,
            },
        ))
    }
}

/// A call to a `@UseResult` procedure that the compile checked, as the rule that reports a
/// discarded result reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, jaic_codec::Codec)]
pub struct Discard {
    /// The procedure declares a result.
    pub returns: bool,
    /// An argument is a pointer (or a spread), so the call may change what it points to.
    pub by_pointer: bool,
    /// The procedure is noted `@Locks`: its result says whether the lock was taken.
    pub locks: bool,
    /// The first argument has the type of the call's result.
    pub same_type: bool,
}

/// What lowering one body made the marks hold, for a stored body to replay (see
/// `unit_cache::marks`): the names it resolved to declarations of covered files, the imports it
/// went through, the calls whose results it discarded, and where its variables were declared.
pub(crate) struct MarkLog {
    pub names: Vec<(Span, Box<[EntityId]>)>,
    pub imports: Vec<(crate::sema::ScopeId, usize)>,
    pub discards: Vec<(Span, Discard)>,
    /// How many entities, and how many note reads, there were when the body began.
    pub entities_start: usize,
    pub notes_before: usize,
}

struct Scan {
    locals: HashMap<Span, Vec<EntityId>>,
    files: HashSet<FileId>,
    imports: HashSet<FileId>,
}

/// The record of one compile. See the module docs.
pub struct Marks {
    /// Names and variables are recorded, for the rules that read them.
    uses: bool,
    /// Calls to `@UseResult` procedures are kept, for the rule that reports their discarded results.
    results: bool,
    discards: HashMap<Span, Discard>,
    /// The last watched call, kept until a statement says it is one.
    last_call: Option<(Span, Discard)>,
    /// The notes compile-time code read are kept, for the rules that report the ones nothing read.
    notes: bool,
    note_reads: HashSet<crate::interp::note_watch::NotePlace>,
    covered: RefCell<HashMap<FileId, bool>>,
    /// The last answers by file, so the usual case is a compare and no hashing: a name is
    /// resolved far more often than a file is met.
    recent: [Cell<(u32, u8)>; RECENT],
    /// Where each group of declarations a name resolved to is named, when the group holds a
    /// procedure a covered file declares: the index of its spans in `mention_spans`, by the
    /// declarations. A name of a large overload set is one entry however many calls name it.
    mention_sets: HashMap<Box<[EntityId]>, u32>,
    mention_spans: Vec<Vec<Span>>,
    /// The groups of `mention_sets` each procedure of a covered file belongs to, made when the
    /// rules first ask.
    mentions: OnceCell<HashMap<ProcId, Vec<u32>>>,
    /// The syntax trees of covered files as the compile parsed them, and, for those it lexed
    /// itself, their tokens and comments: the rules read them and nothing is read again.
    trees: HashMap<FileId, Arc<crate::ast::File>>,
    lexed: HashMap<FileId, Arc<Lexed>>,
    /// The variables of covered files, found when the rules first ask.
    scan: OnceCell<Scan>,
    bodies: OnceCell<HashMap<Span, Vec<ProcId>>>,
    headers: OnceCell<HashMap<Span, Vec<ProcId>>>,
}

impl Marks {
    /// Keep the calls to `@UseResult` procedures as well.
    #[must_use]
    pub fn with_results(mut self, results: bool) -> Self {
        self.results = results;
        self
    }

    pub fn new(uses: bool, notes: bool) -> Self {
        Self {
            uses,
            results: false,
            discards: HashMap::default(),
            last_call: None,
            notes,
            note_reads: HashSet::default(),
            covered: RefCell::default(),
            recent: std::array::from_fn(|_| Cell::new((u32::MAX, 0))),
            trees: HashMap::default(),
            lexed: HashMap::default(),
            scan: OnceCell::new(),
            mention_sets: HashMap::default(),
            mention_spans: Vec::new(),
            mentions: OnceCell::new(),
            bodies: OnceCell::new(),
            headers: OnceCell::new(),
        }
    }
}

impl Compiler {
    /// Whether a compile is keeping marks for the rules `jaic` owns.
    pub fn has_marks(&self) -> bool {
        self.ed.marks.is_some()
    }

    /// Whether the marks cover `file`: it is on disk and outside the standard library. A file
    /// spelled inside the library folder is decided by its text alone; only the others, which
    /// are the program's own, are resolved to a real path. (`is_library_file` is not used: its
    /// cache is a recorded write that lookups must not make.)
    #[inline]
    pub fn marks_cover(&self, file: FileId) -> bool {
        let Some(marks) = &self.ed.marks else {
            return false;
        };

        let slot = &marks.recent[file.0 as usize % RECENT];

        if slot.get().0 == file.0 {
            return slot.get().1 == 1;
        }

        if let Some(&known) = marks.covered.borrow().get(&file) {
            slot.set((file.0, u8::from(known)));
            return known;
        }

        let covered = match self.src.sources.try_get(file).map(|s| &s.path) {
            Some(SourcePath::File(path)) => self.options.stdlib_root().is_none_or(|stdlib| {
                // The standard library, the bindings an installation has beside it and the
                // builds of the project's bindings are libraries, not the program's own.
                let installed = stdlib.parent().map(|dir| dir.join("bindings"));
                let libraries = std::iter::once(stdlib).chain(installed.as_deref()).chain(
                    self.options
                        .bindings
                        .built
                        .iter()
                        .map(|(_, dir)| dir.as_path()),
                );
                let canonical = self.src.fs.canonical(path);

                !libraries.into_iter().any(|dir| {
                    within(path, dir) || canonical.starts_with(self.src.fs.canonical(dir))
                })
            }),
            _ => false,
        };

        marks.covered.borrow_mut().insert(file, covered);
        slot.set((file.0, u8::from(covered)));
        covered
    }

    /// Parses a program's own file for the compile, keeping its tokens and comments for the
    /// rules. `None` when no rule wants the file kept, or the text does not lex cleanly (the
    /// ordinary parse says why).
    pub(crate) fn marks_parse(
        &mut self,
        file: FileId,
        text: &str,
    ) -> Option<Result<crate::ast::File, crate::diagnostics::Diagnostic>> {
        if !self.marks_cover(file) {
            return None;
        }

        let (parsed, lexed) = Lexed::parse(file, text)?;

        if parsed.is_ok() {
            self.marks_keep_lexed(file, lexed);
        }

        Some(parsed)
    }

    /// Keeps the tokens and comments of `file` for the rules when it is a covered file.
    pub(crate) fn marks_keep_lexed(&mut self, file: FileId, lexed: Lexed) {
        if self.marks_cover(file)
            && let Some(marks) = &mut self.ed.marks
        {
            marks.lexed.insert(file, Arc::new(lexed));
        }
    }

    /// A log for a body about to be lowered, when the compile keeps marks.
    pub(crate) fn marks_new_log(&self) -> Option<MarkLog> {
        let marks = self.ed.marks.as_ref()?;

        Some(MarkLog {
            names: Vec::new(),
            imports: Vec::new(),
            discards: Vec::new(),
            entities_start: self.ns.entities.len(),
            notes_before: marks.note_reads.len(),
        })
    }

    /// What the marks keep: whether names and imports are, whether calls to `@UseResult`
    /// procedures are, and whether the notes compile-time code reads are.
    pub(crate) fn marks_kept(&self) -> Option<(bool, bool, bool)> {
        self.ed.marks.as_ref().map(|m| (m.uses, m.results, m.notes))
    }

    /// How many notes compile-time code has read in the compile.
    pub(crate) fn marks_note_count(&self) -> usize {
        self.ed.marks.as_ref().map_or(0, |m| m.note_reads.len())
    }

    /// Keeps the call at `span` as one whose result is discarded, from a stored body.
    pub(crate) fn marks_set_discard(&mut self, span: Span, discard: Discard) {
        if let Some(marks) = &mut self.ed.marks {
            marks.discards.insert(span, discard);
        }
    }

    /// Whether the compile watches which notes compile-time code reads.
    pub fn has_note_marks(&self) -> bool {
        self.ed.marks.as_ref().is_some_and(|m| m.notes)
    }

    /// Reads the interpreter saw: kept by place.
    pub(crate) fn marks_note_reads(&mut self, reads: &[crate::interp::note_watch::NoteRead]) {
        if let Some(marks) = &mut self.ed.marks
            && marks.notes
        {
            marks
                .note_reads
                .extend(reads.iter().map(|r| r.note.clone()));
        }
    }

    /// Where the notes written in `file` were read by compile-time code, from the editor's record
    /// or the compile's marks.
    pub fn note_reads_in(&self, file: FileId) -> Vec<Span> {
        if self.ed.facts().is_some() {
            return self
                .ide_note_readers_in(file)
                .into_iter()
                .map(|(span, _)| span)
                .collect();
        }

        let Some(marks) = &self.ed.marks else {
            return Vec::new();
        };
        let source = self.src.sources.get(file);

        if source.path.as_file().is_none() {
            return Vec::new();
        }

        let path = crate::paths::program_path(&source.path.to_string());

        marks
            .note_reads
            .iter()
            .filter(|p| *p.path == *path)
            .map(|p| Span {
                file,
                start: source.offset_of(p.start.0, p.start.1),
                end: source.offset_of(p.end.0, p.end.1),
            })
            .collect()
    }

    /// Keeps the tree of `file` for the rules when it is a covered file.
    pub(crate) fn marks_keep(&mut self, file: FileId, tree: crate::ast::File) {
        if self.ed.marks.is_some()
            && self.marks_cover(file)
            && let Some(marks) = &mut self.ed.marks
        {
            marks.trees.insert(file, Arc::new(tree));
        }
    }

    /// The tree the compile parsed for `file`, when it kept it.
    pub fn marked_tree(&self, file: FileId) -> Option<Arc<crate::ast::File>> {
        self.ed.marks.as_ref()?.trees.get(&file).cloned()
    }

    /// The tree, tokens and comments of `file` an editor record with `keep_lexed` kept.
    pub fn ide_lexed_source(
        &self,
        file: FileId,
    ) -> Option<(Arc<crate::parser::SharedParse>, Arc<Lexed>)> {
        self.ed.facts()?.lexed.get(&file).cloned()
    }

    /// Frees what `keep_lexed` kept of the files `forget` accepts: a linter's, once it has read
    /// a file or knows it will not.
    pub fn ide_forget_lexed_sources(&mut self, forget: impl Fn(FileId) -> bool) {
        if let Some(facts) = self.ed.facts_mut() {
            facts.lexed.retain(|&file, _| !forget(file));
        }
    }

    /// The tokens and comments the compile lexed for `file`, when it kept them.
    pub fn marked_lexed(&self, file: FileId) -> Option<Arc<Lexed>> {
        self.ed.marks.as_ref()?.lexed.get(&file).cloned()
    }

    /// A name at `span` resolved to `ids`: each is marked used, which is one store into the
    /// entity the lookup just read. A procedure also keeps where it was named, for the ones a
    /// covered file declares. A group of declarations already kept costs one hash of the group,
    /// not a look at each member, so a name of a large overload set stays cheap.
    #[inline]
    pub(crate) fn marks_named(&mut self, span: Span, ids: &[EntityId]) {
        if !self.ed.marks.as_ref().is_some_and(|m| m.uses) {
            return;
        }

        self.marks_log_names(span, ids);

        let Some(marks) = self.ed.marks.as_mut() else {
            return;
        };

        if let Some(&at) = marks.mention_sets.get(ids) {
            marks.mention_spans[at as usize].push(span);
            return;
        }

        self.marks_first_mention(span, ids);
    }

    /// Keeps what the body being lowered resolved a name to, when it is a declaration of a covered
    /// file.
    #[inline]
    fn marks_log_names(&self, span: Span, ids: &[EntityId]) {
        self.with_mark_log(|held| {
            let covered: Box<[EntityId]> = ids
                .iter()
                .copied()
                .filter(|&id| self.marks_cover(self.entity(id).span.file))
                .collect();

            if !covered.is_empty() {
                held.names.push((span, covered));
            }
        });
    }

    /// A group of declarations not kept yet is named: marks each used and keeps the group when it
    /// holds a procedure of a covered file.
    #[inline(never)]
    fn marks_first_mention(&mut self, span: Span, ids: &[EntityId]) {
        let mut procedure = false;

        for &id in ids {
            self.entity(id).used.store(true, Ordering::Relaxed);
            procedure |= self.entity_is_covered_proc(id);
        }

        if !procedure {
            return;
        }

        if let Some(marks) = &mut self.ed.marks {
            let at = marks.mention_spans.len() as u32;

            marks.mention_spans.push(vec![span]);
            marks.mention_sets.insert(ids.into(), at);
        }
    }

    /// Whether `id` is resolved to a procedure that a covered file declares.
    fn entity_is_covered_proc(&self, id: EntityId) -> bool {
        let e = self.entity(id);

        matches!(
            e.state,
            EntityState::Done(
                Resolved::Proc(_)
                    | Resolved::ProcSet(_)
                    | Resolved::Const {
                        value: Value::Proc(_),
                        ..
                    }
            )
        ) && self.marks_cover(e.span.file)
    }

    /// The groups of declarations each procedure a covered file declares belongs to.
    fn marked_mention_index(&self) -> &HashMap<ProcId, Vec<u32>> {
        static NONE: std::sync::OnceLock<HashMap<ProcId, Vec<u32>>> = std::sync::OnceLock::new();

        let Some(marks) = &self.ed.marks else {
            return NONE.get_or_init(HashMap::default);
        };

        marks.mentions.get_or_init(|| {
            let mut index: HashMap<ProcId, Vec<u32>> = HashMap::default();

            for (ids, &at) in &marks.mention_sets {
                for &id in ids {
                    let e = self.entity(id);

                    if !self.marks_cover(e.span.file) {
                        continue;
                    }

                    let procs: &[ProcId] = match &e.state {
                        EntityState::Done(
                            Resolved::Proc(p)
                            | Resolved::Const {
                                value: Value::Proc(p),
                                ..
                            },
                        ) => std::slice::from_ref(p),
                        EntityState::Done(Resolved::ProcSet(ps)) => ps,
                        _ => continue,
                    };

                    for &p in procs {
                        let sets = index.entry(p).or_default();

                        if !sets.contains(&at) {
                            sets.push(at);
                        }
                    }
                }
            }

            index
        })
    }

    /// A lookup found a name through import `index` of `scope`.
    #[inline]
    pub(crate) fn marks_import_used(&self, scope: crate::sema::ScopeId, index: usize) {
        if self.ed.marks.as_ref().is_some_and(|m| m.uses) {
            self.scope(scope).imports[index].used.set();

            self.with_mark_log(|held| held.imports.push((scope, index)));
        }
    }

    /// Whether a lookup found a name through import `index` of `scope` while the compile kept marks.
    pub fn marked_import_used(&self, scope: crate::sema::ScopeId, index: usize) -> bool {
        self.scope(scope).imports[index].used.get()
    }

    /// Whether some name resolved to `id` while the compile kept marks.
    pub fn marked_used(&self, id: EntityId) -> bool {
        self.entity(id).used.load(Ordering::Relaxed)
    }

    /// The variables of covered files, by where each is declared, and the files with one that no
    /// name resolved to. A rule that reports an unused variable has to find one in the file it
    /// reports. Read from the entities when first asked, so a compile whose rules report
    /// nothing pays for one pass.
    fn marked_scan(&self) -> Option<&Scan> {
        let marks = self.ed.marks.as_ref()?;

        Some(marks.scan.get_or_init(|| {
            let mut locals: HashMap<Span, Vec<EntityId>> = HashMap::default();

            for (i, e) in self.ns.entities.iter().enumerate() {
                if matches!(e.kind, EntityKind::Local { .. }) && self.marks_cover(e.span.file) {
                    locals.entry(e.span).or_default().push(EntityId(i as u32));
                }
            }

            let mut files = HashSet::default();

            for (span, ids) in &locals {
                if !files.contains(&span.file)
                    && !ids.iter().any(|&id| self.marked_used(id))
                    && ids.iter().any(|&id| {
                        // Written in the source: the `it` of a `for` is made over the whole
                        // statement, and no rule asks about it.
                        self.src
                            .sources
                            .snippet(*span)
                            .starts_with(self.entity(id).name.as_str())
                    })
                {
                    files.insert(span.file);
                }
            }

            let mut imports = HashSet::default();

            for scope in self.ns.scopes.iter() {
                for entry in &scope.imports {
                    let file = entry.import.span.file;

                    if !entry.used.get() && self.marks_cover(file) {
                        imports.insert(file);
                    }
                }
            }

            for e in self.ns.entities.iter() {
                if matches!(e.kind, EntityKind::Import(_))
                    && !e.used.load(Ordering::Relaxed)
                    && self.marks_cover(e.span.file)
                {
                    imports.insert(e.span.file);
                }
            }

            Scan {
                locals,
                files,
                imports,
            }
        }))
    }

    /// The covered files that declare a variable none of whose instances a name resolved to.
    pub fn marked_files_with_unused(&self) -> HashSet<FileId> {
        self.marked_scan().map_or_default(|s| s.files.clone())
    }

    /// Whether the compile keeps the calls to `@UseResult` procedures.
    #[inline]
    pub(crate) fn marks_watch_results(&self) -> bool {
        self.ed.marks.as_ref().is_some_and(|m| m.results)
    }

    /// A call at `span` to `proc` is one a rule reads: it is in a covered file and the
    /// procedure is noted `@UseResult`.
    pub(crate) fn marks_wants_call(&self, proc: ProcId, span: Span) -> bool {
        self.marks_watch_results()
            && self.marks_cover(span.file)
            && self.proc_has_note(proc, "UseResult")
    }

    /// Holds what the call at `span` was until a statement says the call is one.
    pub(crate) fn marks_call(&mut self, span: Span, discard: Discard) {
        if let Some(marks) = &mut self.ed.marks {
            marks.last_call = Some((span, discard));
        }
    }

    /// The statement `call` is a call whose result is thrown away: keeps what it was.
    pub(crate) fn marks_discarded(&mut self, call: Span) {
        if let Some(marks) = &mut self.ed.marks
            && let Some((span, discard)) = marks.last_call.take()
            && span == call
        {
            marks.discards.insert(span, discard);

            self.with_mark_log(|held| held.discards.push((span, discard)));
        }
    }

    /// What the compile recorded of the call at `span` to a `@UseResult` procedure.
    pub fn marked_discard(&self, span: Span) -> Option<Discard> {
        self.ed.marks.as_ref()?.discards.get(&span).copied()
    }

    /// The files with a call to a `@UseResult` procedure.
    pub fn marked_files_with_discards(&self) -> HashSet<FileId> {
        self.ed
            .marks
            .as_ref()
            .map_or_default(|m| m.discards.keys().map(|s| s.file).collect())
    }

    /// The covered files that write an import no lookup went through and no name resolved to.
    pub fn marked_files_with_unused_imports(&self) -> HashSet<FileId> {
        self.marked_scan().map_or_default(|s| s.imports.clone())
    }

    /// The runtime variables declared at `span`.
    pub fn marked_locals_at(&self, span: Span) -> Vec<EntityId> {
        self.marked_scan()
            .and_then(|s| s.locals.get(&span))
            .cloned()
            .unwrap_or_default()
    }

    /// How much the marks hold: the procedures a covered file declares that a name resolved to.
    /// Variables and uses are kept on the entities and cost nothing until a rule asks.
    pub fn marked_counts(&self) -> MarkCounts {
        MarkCounts {
            mentioned: self.marked_mention_index().len(),
        }
    }

    /// Where `proc` is named in the covered files.
    pub fn marked_mentions(&self, proc: ProcId) -> Vec<Span> {
        let Some(marks) = &self.ed.marks else {
            return Vec::new();
        };
        let mut spans: Vec<Span> = self
            .marked_mention_index()
            .get(&proc)
            .into_iter()
            .flatten()
            .flat_map(|&at| marks.mention_spans[at as usize].iter().copied())
            .collect();

        spans.sort_by_key(|s| (s.file.0, s.start));
        spans
    }

    fn marked_procs(
        &self,
        at: impl Fn(&crate::sema::procs::ProcInfo) -> Option<Span>,
    ) -> HashMap<Span, Vec<ProcId>> {
        let mut out: HashMap<Span, Vec<ProcId>> = HashMap::default();

        for i in 0..self.pr.procs.len() {
            let id = ProcId(i as u32);

            let info = self.proc(id);

            // Decided by the header's file first: asking a procedure for its body parses it.
            if !self.marks_cover(info.lit.header.span.file) {
                continue;
            }

            if let Some(span) = at(info) {
                out.entry(span).or_default().push(id);
            }
        }

        out
    }

    /// The procedures made from the header at `span`.
    pub fn marked_procs_with_header(&self, span: Span) -> Vec<ProcId> {
        let Some(marks) = &self.ed.marks else {
            return Vec::new();
        };

        marks
            .headers
            .get_or_init(|| self.marked_procs(|p| Some(p.lit.header.span)))
            .get(&span)
            .cloned()
            .unwrap_or_default()
    }

    /// [`Compiler::ide_body_checked_until`] for a compile that keeps marks.
    pub fn marked_body_checked_until(&self, body: Span) -> Option<u32> {
        let marks = self.ed.marks.as_ref()?;
        let procs = marks
            .bodies
            .get_or_init(|| self.marked_procs(|p| Some(p.lit.body()?.span)));

        self.failure_inside(procs.get(&body).map_or(&[][..], Vec::as_slice), body)
    }

    /// The body at `span` checked to the end in every instance.
    pub fn marked_body_is_clean(&self, body: Span) -> bool {
        let Some(marks) = &self.ed.marks else {
            return false;
        };
        let procs = marks
            .bodies
            .get_or_init(|| self.marked_procs(|p| Some(p.lit.body()?.span)));
        let mut done = false;

        for &id in procs.get(&body).map_or(&[][..], Vec::as_slice) {
            match self.proc(id).body_state {
                BodyState::Done => done = true,
                BodyState::Queued | BodyState::Lowering => return false,
                BodyState::NotNeeded | BodyState::Deferred => {}
            }
        }

        done
    }
}

/// Whether `path` is spelled inside `folder`, compared by its bytes: this runs for every file
/// the standard library loads, and component by component it is the dearest part of a compile
/// that keeps marks.
fn within(path: &std::path::Path, folder: &std::path::Path) -> bool {
    let (path, folder) = (
        path.as_os_str().as_encoded_bytes(),
        folder.as_os_str().as_encoded_bytes(),
    );
    let separator = |b: u8| std::path::is_separator(char::from(b));
    let folder = match folder.split_last() {
        Some((&last, init)) if separator(last) => init,
        _ => folder,
    };

    path.strip_prefix(folder)
        .is_some_and(|rest| rest.first().is_none_or(|&b| separator(b)))
}
