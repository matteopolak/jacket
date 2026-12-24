//! The language server applies `jacket.toml` on save. Unfinished typing never changes active settings or produces configuration warnings.
//!
//! ## Saved snapshot and open buffer
//!
//! - `Session` keeps the editable document apart from its saved snapshot. Project discovery, completion, linting and formatting read the snapshot.
//! - `textDocument/didSave` commits the buffer, invalidates dependent analysis and refreshes diagnostics. Embedded clients call `Session::save`.
//! - An invalid saved configuration warns once per distinct problem and falls back to defaults. Saving a fix resets the warning.
//! - Closing without saving discards edits. Watched-file events read disk, not the buffer, so there are no duplicate warnings.
//!
//! ## Changing the lifecycle
//!
//! Route config readers through the saved snapshot (`config::SessionFiles`, `auto_import::Sources`) and update both when the lifecycle changes. Lookup, defaults and validation live in `jacket-config`. There is no debounce and no per-keystroke application.

use std::borrow::Cow;
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use jaic::ide::{IdeLayout, IdeName};
use jaic::parser::Syntax;

use self::parsing::Parse;
use crate::analysis::{Span, Token};
use crate::exports::FileScan;
use crate::semantic::{self, Environment};
use crate::{DocumentUri, Limits, analysis::Analysis, position::LineIndex};

pub(crate) struct Document {
    pub(crate) version: i32,
    /// Shared with whatever works on this version of the text (a parse on a thread, a request's
    /// compile), so none of them copies it.
    pub(crate) text: Arc<str>,
    /// `semantic::text_key(text)`, worked out once when the text arrives: nothing hashes the
    /// text of a document again.
    pub(crate) key: (u64, usize),
    pub(crate) index: LineIndex,
    /// Whether `text` has an `#asm` block anywhere, worked out on first use.
    pub(crate) asm: OnceCell<bool>,
    /// The links in `text`'s doc comments, found on first use.
    sites: OnceCell<Vec<jaic::docs::Site>>,
    /// `text` lexed and parsed.
    syntax: OnceCell<Syntax>,
    /// `ide_text()` lexed and parsed, when it is not `text` (there is lexical damage).
    ide_syntax: OnceCell<Syntax>,
    pub(crate) lexical_damage: Vec<Span>,
    /// The parse of `text` is being made on a thread (see `Session::parsing`): nothing reads
    /// the document until it is taken in.
    pub(crate) parsing: bool,
    /// The outline made with the parse, until `Session::rebuild` takes it.
    outline: Cell<Option<Analysis>>,
    /// The parse a replaced body is read from, kept for `Session::rebuild` to hand on.
    edit_parse: Cell<Option<((u64, usize), jaic::ide::EditParse)>>,
    /// The names `text` exports, found on first use (or with the parse, on its thread).
    scan: OnceCell<Arc<FileScan>>,
    /// The outline as the protocol writes it, made on first use or ahead on a thread (see
    /// `Session::document_symbols_text`).
    symbols: OnceCell<Arc<str>>,
}

impl Document {
    /// `text`, of which nothing is made yet.
    pub(crate) fn new(version: i32, text: Arc<str>, key: (u64, usize), index: LineIndex) -> Self {
        Self {
            version,
            key,
            text,
            index,
            asm: OnceCell::new(),
            sites: OnceCell::new(),
            syntax: OnceCell::new(),
            ide_syntax: OnceCell::new(),
            lexical_damage: Vec::new(),
            parsing: false,
            outline: Cell::new(None),
            edit_parse: Cell::new(None),
            scan: OnceCell::new(),
            symbols: OnceCell::new(),
        }
    }

    /// `text`, whose parse is being made on a thread.
    pub(crate) fn waiting(
        version: i32,
        text: Arc<str>,
        key: (u64, usize),
        index: LineIndex,
    ) -> Self {
        Self {
            parsing: true,
            ..Self::new(version, text, key, index)
        }
    }

    /// `text` with its parse.
    pub(crate) fn parsed(
        version: i32,
        text: Arc<str>,
        key: (u64, usize),
        index: LineIndex,
        parse: Parse,
    ) -> Self {
        let mut document = Self::new(version, text, key, index);

        document.take(parse);
        document
    }

    /// Takes in the parse of `text`.
    pub(crate) fn take(&mut self, parse: Parse) {
        // The doc comment lookups on this thread (hover, completion, the code in comments) read
        // this lexing rather than lexing the text again.
        jaic::docs::share_lexed(&self.text, &parse.syntax.lexed);
        self.syntax = OnceCell::from(parse.syntax);
        self.ide_syntax = parse.ide_syntax.map_or_else(OnceCell::new, OnceCell::from);
        self.lexical_damage = parse.damage;
        self.outline.set(Some(parse.analysis));
        self.edit_parse.set(parse.recovered);
        self.sites = parse.sites.map_or_else(OnceCell::new, OnceCell::from);
        self.scan = parse.scan.map_or_else(OnceCell::new, OnceCell::from);
        self.parsing = false;
    }

    /// The parse a replaced body is read from, once.
    pub(crate) fn take_edit_parse(&self) -> Option<((u64, usize), jaic::ide::EditParse)> {
        self.edit_parse.take()
    }

    /// The outline made with the parse, once.
    pub(crate) fn take_outline(&self) -> Option<Analysis> {
        self.outline.take()
    }

    /// `text`'s tokens, comments and tree, shared by the requests on this version.
    pub(crate) fn syntax(&self) -> &Syntax {
        debug_assert!(
            !self.parsing,
            "a document was read before its parse came in"
        );
        self.syntax
            .get_or_init(|| Syntax::new(jaic::source::FileId(0), &self.text))
    }

    /// The syntax of `text`, if something made it already.
    pub(crate) fn syntax_if_made(&self) -> Option<&Syntax> {
        self.syntax.get()
    }

    /// The names `text` exports.
    pub(crate) fn scan(&self) -> &Arc<FileScan> {
        self.scan
            .get_or_init(|| Arc::new(crate::exports::scan_syntax(&self.text, self.syntax())))
    }

    /// `ide_text()`'s tokens, comments and tree.
    pub(crate) fn ide_syntax(&self) -> &Syntax {
        if self.lexical_damage.is_empty() {
            return self.syntax();
        }

        self.ide_syntax
            .get_or_init(|| Syntax::new(jaic::source::FileId(0), &self.ide_text()))
    }

    /// [`Self::ide_text`] as the bytes a compile is given: the document's own allocation when
    /// nothing is masked, else the masked copy.
    pub(crate) fn ide_bytes(&self) -> Arc<[u8]> {
        match crate::lexical_recovery::mask(&self.text, &self.lexical_damage) {
            Some(masked) => {
                crate::semantic::copied(masked.len());
                Arc::from(masked.as_bytes())
            }
            None => Arc::from(self.text.clone()),
        }
    }

    pub(crate) fn ide_text(&self) -> Cow<'_, str> {
        crate::lexical_recovery::mask(&self.text, &self.lexical_damage)
            .map_or(Cow::Borrowed(self.text.as_ref()), Cow::Owned)
    }

    pub(crate) fn same_positions(&self, text: &str) -> bool {
        &*self.text == text || (!self.lexical_damage.is_empty() && self.ide_text().as_ref() == text)
    }

    pub(crate) fn has_asm(&self) -> bool {
        *self
            .asm
            .get_or_init(|| self.text.contains(jaic::lexicon::spelled::ASM))
    }

    pub(crate) fn sites(&self) -> &[jaic::docs::Site] {
        self.sites
            .get_or_init(|| jaic::docs::sites_of(&self.text, &self.syntax().lexed))
    }
}

/// An analysis of a document's text that parsed, and that text: its offsets are in it, not in
/// the document as it is now.
pub(crate) struct Parsed {
    pub(crate) analysis: Rc<Analysis>,
    pub(crate) text: Arc<str>,
}

/// The tokens whose span holds `byte` (touching it at either end), in order, found by binary
/// search: `tokens` are in source order.
pub(crate) fn tokens_at(tokens: &[Token], byte: usize) -> impl Iterator<Item = (usize, &Token)> {
    let first = tokens.partition_point(|t| t.span.end < byte);

    tokens[first..]
        .iter()
        .enumerate()
        .map(move |(i, t)| (first + i, t))
        .take_while(move |(_, t)| t.span.start <= byte)
        .filter(move |(_, t)| byte <= t.span.end)
}

/// Byte ranges each other target skipped, by file and target.
type Unreached = BTreeMap<(PathBuf, u8), Vec<(usize, usize)>>;

/// The open documents and everything answered from them: diagnostics, completion, navigation,
/// hover and the rest. It does no I/O of its own; files come from the [`Environment`], and
/// [`JsonSession`](crate::JsonSession) puts the protocol on top.
pub struct Session {
    pub(crate) limits: Limits,
    pub(crate) documents: BTreeMap<DocumentUri, Document>,
    /// Parses the open documents on a thread once compiles go to workers.
    pub(crate) parses: parsing::Parses,
    pub(crate) analyses: BTreeMap<DocumentUri, Rc<Analysis>>,
    /// Last analysis of each document that parsed, with the text it was built from: completion
    /// keeps offering its names while the text being typed does not parse.
    pub(crate) parsed: BTreeMap<DocumentUri, Parsed>,
    /// What type-checked answers read their files and compiler options from.
    pub(crate) environment: Environment,
    pub(crate) semantic: RefCell<semantic::Cache>,
    pub(crate) call_graphs: RefCell<BTreeMap<DocumentUri, Rc<crate::hierarchy::CallGraph>>>,
    pub(crate) polymorph_index: RefCell<crate::polymorphs::Index>,
    /// `Cache::recorded_version` as of the last time discovery was given the recorded builds.
    synced_builds: std::cell::Cell<u64>,
    /// Open `jacket.toml` files: settings for the lints of documents under their directory.
    /// They are not Jai documents, so they get no analysis or diagnostics of their own.
    pub(crate) lint_configs: BTreeMap<DocumentUri, Document>,
    /// Configuration snapshots committed by opening or saving, separate from edits.
    pub(crate) saved_configs: BTreeMap<DocumentUri, String>,
    /// Where dependency hints in a `jacket.toml` come from; none, no hints.
    pub(crate) dependency_source: Option<Rc<dyn crate::manifest::dependencies::Source>>,
    /// Auto-import completion is on (`jai.completion.autoImport`).
    pub(crate) auto_import: bool,
    /// What bounds the compile-time code of a check (the client's settings).
    pub(crate) check_limits: jaic::ide::lint_compile::CheckLimits,
    /// Whether to tell the client when a limit stops a check (`jai/compileTimeLimit`).
    pub(crate) limit_notices: bool,
    /// What accepting a procedure completion inserts (`jai.completion.callSnippets`).
    call_snippets: crate::call_snippets::CallSnippets,
    /// The client takes snippet completion items (`completionItem.snippetSupport`).
    snippet_support: bool,
    /// The client takes snippet edits in a workspace edit (`snippetEditSupport`).
    pub(crate) snippet_edits: bool,
    /// Declarations at least this many lines long get a hint at their closing brace.
    pub(crate) closing_brace_min_lines: usize,
    /// `jaifmt` as the client names it (`jai.formatter.path`); unset, it is looked for.
    pub(crate) formatter_path: Option<PathBuf>,
    /// The folder the stdlib's auto-import index is kept in between runs (see
    /// `auto_import::stdlib_store`); none keeps it in memory only.
    pub(crate) index_store: Option<PathBuf>,
    /// "Run test" and "Debug test" lenses are offered (`jai.tests.codeLens`).
    pub(crate) test_lenses: bool,
    /// "Run" and "Debug" lenses are offered over a program's `main` (`codeLens.run`).
    pub(crate) run_lenses: bool,
    /// The client's workspace folders: projects without a `jacket.toml` are inferred in them.
    pub(crate) workspace_folders: Vec<PathBuf>,
    /// What modules and project files declare, for auto-import completion.
    pub(crate) index: RefCell<crate::auto_import::Index>,
    /// Reads the stdlib's module index on a thread of its own once compiles go to workers.
    pub(crate) stdlib_reader: RefCell<crate::auto_import::StdlibReader>,
    pub(crate) workspace_scanner: RefCell<crate::auto_import::WorkspaceScanner>,
    /// The identity of each path asked about (`jaic::paths::file_identity`), so a file is
    /// resolved once, not once per request: the cache of `semantic`, which every compile reads
    /// too. A path keeps its identity till a file is created or deleted (`inputs_changed`),
    /// which empties it, as it does the folder listings.
    pub(crate) keys: Arc<jaic::paths::CanonCache>,
    /// The text of each generated source (`add_build_string`, `#import,string`) a location
    /// pointed into, by the `jai-generated:` URI it was given (`generated_uri`).
    generated: RefCell<std::collections::BTreeMap<String, std::sync::Arc<str>>>,
    /// Bumped by anything that can change a compile's inputs: an open document, a file on
    /// disk, the workspace folders.
    generation: std::cell::Cell<u64>,
    /// `generation`, but not moved by an edit that leaves the shape of its file as it was
    /// (`Session::buffer_edited`): what the programs of the workspace are made of.
    shape_generation: std::cell::Cell<u64>,
    /// The lint settings found for each folder, as of a `config_epoch` (`Session::lint_config_shared`).
    pub(crate) lint_settings: RefCell<LintSettings>,
    /// The hash and line index of the text of each workspace file the diagnostics snapshots
    /// read, by the text they were made from (`Session::text_facts`).
    pub(crate) snapshot_texts: RefCell<jaic::fxhash::HashMap<PathBuf, SnapshotText>>,
    /// The last `compile_inputs` answers, the newest last, with the generation, document and
    /// text each was for: working them out reads folders and copies every open document,
    /// which a burst of requests on one version would otherwise repeat. Two, as completion
    /// asks about the document's own text and its placeholder copy in turn.
    /// The text is `None` when it was the document's own.
    inputs: RefCell<Vec<InputsMemo>>,
    /// Filesystem-proven identities of open documents, invalidated with every input change.
    open_file_identities: RefCell<Option<Vec<(PathBuf, DocumentUri)>>>,
    /// See `load_walks`.
    load_walks: std::cell::Cell<usize>,
    /// The code each other target's compile skipped too (by file and target, byte ranges), for
    /// the generation it was found in: not compiled for again. Code no target checks (a file
    /// nothing loads, a branch on yet another CPU) would otherwise compile every target on
    /// every hover, more of them than the cache keeps.
    unreached: RefCell<(u64, Unreached)>,
    /// Requests never compile (see `defer_compiles`): what has no compile to answer from is
    /// answered from an older one or left out.
    defer_compiles: std::cell::Cell<bool>,
    /// Depth of the work that is allowed to compile while `defer_compiles` is on: the
    /// diagnostics check and the compiles made while input is quiet.
    background: std::cell::Cell<u32>,
    /// A request was answered from an older compile while the one for the text now was on a
    /// worker (`checked`): the client fetches its answers again once that one is in.
    pub(crate) answered_older: std::cell::Cell<bool>,
    /// The text a request wanted compiled but had no compile for: compiled by `warm_pending`
    /// once input is quiet, so the next request finds it. `None` for the document's own text,
    /// as it is by then.
    compile_pending: RefCell<Option<(DocumentUri, Option<String>)>>,
    /// The answer being made used a compile of older text (see `stale`).
    stale_used: std::cell::Cell<bool>,
    /// A request skipped running the project's build files, so its inputs are not kept.
    builds_skipped: std::cell::Cell<bool>,
    workspace_index: RefCell<indexing::WorkspaceIndex>,
    /// The programs indexing checked that left no build facts (a compile with errors), with what
    /// the check read: they are checked again only when one of those changes.
    checked_unbuilt:
        RefCell<std::collections::BTreeMap<std::path::PathBuf, crate::semantic::Reads>>,
    /// Programs whose closed files were linted right after their check: their diagnostics go
    /// out again with the others' (`lint_closed_files`).
    linted_inline: RefCell<Vec<std::path::PathBuf>>,
    entries: RefCell<indexing::EntryMemo>,
    index_counts: std::cell::Cell<indexing::IndexCounts>,
    /// How many bodies each program's last check made, read from the index store when first
    /// asked for (`indexing::body_counts`).
    body_counts: RefCell<Option<std::collections::BTreeMap<std::path::PathBuf, u32>>>,
    /// The program being indexed, with how many bodies had been checked when it was first tried:
    /// its compile can come back from a worker over several steps.
    body_mark: RefCell<Option<(std::path::PathBuf, u32)>>,
    /// `indexing_pending`'s last answer, which stands while a document is parsed.
    indexing_was: Cell<bool>,
    /// The last indexing step left its program for the lints a worker is making.
    indexing_held: Cell<bool>,
    patience: patience::Patiences,
    workspace_diagnostics: RefCell<workspace_diagnostics::WorkspaceDiagnostics>,
    /// The programs the user unloaded (`unload_program`): not checked while nobody asks.
    unloaded: std::collections::BTreeSet<PathBuf>,
    /// The programs the user loaded (`reload_programs`) that `indexing` leaves out.
    loaded: std::collections::BTreeSet<PathBuf>,
    /// Which programs are checked while nobody asks (`set_indexing`).
    indexing: Indexing,
    /// The lints each document's last full publication had, with the text they were for: the
    /// next compile's publication carries them (see `Session::carried_lints`).
    pub(crate) published_lints: RefCell<BTreeMap<DocumentUri, PublishedLints>>,
    /// Each open document's tokens and type hints from its own program's last compile, which
    /// answer while that compile is out of the cache (see `decorations`).
    kept_decorations: RefCell<decorations::KeptDecorations>,
    /// Each document's last whole semantic classification (see `Session::spliced_pieces`).
    /// Whether the workspace may run its compile-time code, as `semantic::Cache` has it, kept
    /// here so it can be read while the cache is borrowed.
    workspace_trusted: Cell<bool>,
    /// See `set_run_in_editor`.
    run_in_editor: Cell<bool>,
    token_history: RefCell<BTreeMap<DocumentUri, tokens::TokenHistory>>,
}

/// The lints of a document's last full publication and the text they were for.
pub(crate) type PublishedLints = (Arc<str>, Vec<jailint::Lint>);

/// The open files, the root file and the module folders of a compile.
type CompileInputs = (semantic::Buffers, PathBuf, Vec<PathBuf>);

/// What `lint_config_shared` found: the epoch of the settings it read, and each folder's.
pub(crate) type LintSettings = (
    u64,
    jaic::fxhash::HashMap<
        PathBuf,
        Result<std::rc::Rc<jailint::config::Config>, crate::config::Broken>,
    >,
);

/// A file's text, its hash and its line index.
pub(crate) type SnapshotText = (Arc<str>, u64, std::rc::Rc<crate::position::LineIndex>);

/// `compile_inputs`' last answer: generation, document, its text (`None` for the document's
/// own) and the inputs.
type InputsMemo = (u64, DocumentUri, Option<String>, CompileInputs);

/// What completion asks the type checker: the word being typed, the names it could be, and the
/// path of each file they are declared in (by file number).
type Completions = (String, Vec<IdeName>, BTreeMap<u32, String>);

impl Session {
    /// `jaic::paths::file_identity` of `path`, from the session's cache of them.
    pub(crate) fn key(&self, env: &Environment, path: &std::path::Path) -> PathBuf {
        crate::auto_import::memo_key(&self.keys, env, path)
    }

    /// A session over `environment`, which the type-checked answers read their files and
    /// compiler options from.
    pub fn new(limits: Limits, environment: Environment) -> Self {
        let semantic = semantic::Cache::default();
        let keys = semantic.canonical().clone();
        let session = Self {
            limits,
            documents: BTreeMap::new(),
            parses: parsing::Parses::default(),
            analyses: BTreeMap::new(),
            parsed: BTreeMap::new(),
            environment,
            semantic: RefCell::new(semantic),
            call_graphs: RefCell::default(),
            polymorph_index: RefCell::default(),
            synced_builds: std::cell::Cell::new(0),
            lint_configs: BTreeMap::new(),
            saved_configs: BTreeMap::new(),
            dependency_source: None,
            auto_import: true,
            check_limits: jaic::ide::lint_compile::CheckLimits::default(),
            limit_notices: false,
            call_snippets: crate::call_snippets::CallSnippets::default(),
            snippet_support: false,
            snippet_edits: false,
            closing_brace_min_lines: crate::closing_hints::DEFAULT_MIN_LINES,
            formatter_path: None,
            index_store: None,
            test_lenses: true,
            run_lenses: true,
            workspace_folders: Vec::new(),
            index: RefCell::default(),
            stdlib_reader: RefCell::default(),
            workspace_scanner: RefCell::default(),
            keys,
            generated: RefCell::default(),
            generation: std::cell::Cell::new(0),
            shape_generation: std::cell::Cell::new(0),
            lint_settings: RefCell::default(),
            snapshot_texts: RefCell::default(),
            inputs: RefCell::default(),
            open_file_identities: RefCell::default(),
            load_walks: std::cell::Cell::new(0),
            unreached: RefCell::default(),
            defer_compiles: std::cell::Cell::new(false),
            background: std::cell::Cell::new(0),
            answered_older: std::cell::Cell::new(false),
            compile_pending: RefCell::default(),
            stale_used: std::cell::Cell::new(false),
            builds_skipped: std::cell::Cell::new(false),
            workspace_index: RefCell::default(),
            checked_unbuilt: RefCell::default(),
            linted_inline: RefCell::default(),
            entries: RefCell::default(),
            index_counts: std::cell::Cell::default(),
            body_counts: RefCell::default(),
            body_mark: RefCell::default(),
            indexing_was: Cell::new(false),
            indexing_held: Cell::new(false),
            patience: patience::Patiences::default(),
            workspace_diagnostics: RefCell::default(),
            unloaded: std::collections::BTreeSet::new(),
            loaded: std::collections::BTreeSet::new(),
            indexing: Indexing::Programs,
            published_lints: RefCell::default(),
            kept_decorations: RefCell::default(),
            workspace_trusted: Cell::new(true),
            run_in_editor: Cell::new(true),
            token_history: RefCell::default(),
        };

        session
            .semantic
            .borrow_mut()
            .set_syntax(crate::semantic::SyntaxOf::new(limits));
        session
    }
}

pub(crate) fn contains(span: Span, byte: usize) -> bool {
    span.start <= byte && byte <= span.end
}

/// A hover's memory layout line: `size 24, align 8 (4 bytes of padding)` for a type,
/// `offset 8, size 4, align 4 (4 bytes of padding before)` for a field.
fn layout_line(layout: IdeLayout) -> String {
    let bytes = |n: u64| {
        if n == 1 {
            "1 byte".to_owned()
        } else {
            format!("{n} bytes")
        }
    };
    let mut line = match layout.offset {
        Some(offset) => format!(
            "offset {offset}, size {}, align {}",
            layout.size, layout.align
        ),
        None => format!("size {}, align {}", layout.size, layout.align),
    };

    if layout.padding > 0 {
        let before = if layout.offset.is_some() {
            " before"
        } else {
            ""
        };

        line.push_str(&format!(" ({} of padding{before})", bytes(layout.padding)));
    }

    line
}

mod compile;
pub(crate) use compile::Unchecked;
mod completion;
mod config;
mod decorations;
mod documents;
pub use documents::Stage;
mod indexing;
pub(crate) use indexing::Indexing;
mod navigation;
mod parsing;
mod patience;
pub use parsing::verify_relexing;
#[cfg(test)]
#[path = "awaited_compile_tests.rs"]
mod awaited_compile_tests;
#[cfg(test)]
#[path = "path_identity_tests.rs"]
mod path_identity_tests;
mod programs;
#[cfg(test)]
#[path = "stale_build_tests.rs"]
mod stale_build_tests;
mod symbols;
mod tokens;
#[cfg(test)]
#[path = "uri_alias_tests.rs"]
mod uri_alias_tests;
#[cfg(feature = "testing")]
mod verify;
mod workspace_diagnostics;
pub(crate) use workspace_diagnostics::WorkspaceReport;

/// Where the top-level declaration around `byte` starts: the last line before it that begins in
/// column 0 with something other than a closing brace or a comment.
fn enclosing_declaration_start(text: &str, byte: usize) -> usize {
    let mut start = 0;
    let mut at = 0;

    for line in text[..byte].split_inclusive('\n') {
        let top = line
            .chars()
            .next()
            .is_some_and(|c| !c.is_whitespace() && c != '}')
            && !line.starts_with("//");

        if top {
            start = at;
        }

        at += line.len();
    }

    start
}
