//! Type-checked answers for hover and completion: the open documents are compiled with jaic
//! (bundled or on-disk stdlib) and the compiler's editor facts (`jaic::ide`) are queried.
//! Compilation happens on demand and is cached per source text.
mod cache;
mod closed_syntax;
mod compile;
mod diff;
#[cfg(feature = "testing")]
mod digest;
mod doc_map;
mod edited;
mod jobs;
mod made_calls;
mod overlay;
mod parses;
mod queries;
mod units;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use jaic::ide::IdeLayout;
use jaic::sema::{Compiler, Options, SharedFs};
use jaic::service::ServiceProvider;
use jaic::shared::Shared;
use jaic::source::FileId;
use jaic::target::TargetOs;

pub(crate) use self::cache::Cache;
pub use self::cache::{
    CompileKind, CompileRecord, CompileWork, DeclarationFallback, DeclarationFallbacks,
    ProgramReads,
};
pub(crate) use self::closed_syntax::{ClosedSyntax, SyntaxOf};
pub(crate) use self::diff::{common_ends, common_text_ends};
pub(crate) use self::doc_map::{Bias, DocMap};
pub(crate) use self::edited::Placement;
pub(crate) use self::jobs::Priority;
pub(crate) use self::overlay::{Reads, meaning_stamp};
pub(crate) use self::parses::text_key;
pub(crate) use self::parses::{note_parse, parse_error, parse_error_keyed};
pub(crate) use self::queries::CheckFinding;
pub(crate) use self::queries::EvalCost;
pub(crate) use self::queries::LimitKind;

/// Where the language server finds modules: a file system for everything that is not an open
/// document, and compiler options for a main file (import paths, Preload, target). A clone
/// shares them, so a compile can take its own to another thread.
#[derive(Clone)]
pub struct Environment {
    /// Reads files that are not open documents.
    pub fs: SharedFs,
    /// The compiler options for the main file at the given path.
    pub options: Arc<dyn Fn(&Path) -> Options + Send + Sync>,
    /// Compile-time services for trusted workspaces (`services::EditorServices`); `None`
    /// answers every call as unavailable.
    pub services: Option<Arc<dyn ServiceProvider>>,
}

/// Observed semantic analysis coverage, without source text or diagnostic payloads.
#[derive(Clone, Debug, serde::Serialize)]
pub struct SemanticCoverage {
    /// Names the compile the counts are from; the same value means the same compile.
    pub context_id: String,
    /// Passive provenance of the selected analysis/program, not configured CLI intent.
    pub analysis: SemanticAnalysisContext,
    /// The compile read the file asked about.
    pub source_loaded: bool,
    /// Name references the compile recorded in that file.
    pub recorded_references: usize,
    /// Field names in that file the compile tied to a struct.
    pub recorded_fields: usize,
    /// The compile finished without errors.
    pub program_complete: bool,
    /// How many errors the compile reported, in any file.
    pub program_errors: usize,
    /// The target as `Os/Cpu`.
    pub target: String,
}

/// An observed native path. Audit serialization and Debug expose only its opaque identity.
/// Trusted non-redacted consumers may explicitly inspect path; no filesystem lookup occurs.
#[derive(Clone, serde::Serialize)]
pub struct SemanticPath {
    #[serde(skip)]
    pub path: PathBuf,
    /// A hash of the path: equal paths have equal identities, and it reveals nothing else.
    pub identity: String,
}

impl SemanticPath {
    #[cfg(feature = "testing")]
    fn observed(path: PathBuf) -> Self {
        use std::hash::{Hash, Hasher};
        let mut hash = jaic::fxhash::FxHasher::default();

        "semantic-path".hash(&mut hash);
        path.hash(&mut hash);
        Self {
            path,
            identity: format!("path:{:016x}", hash.finish()),
        }
    }
}

impl std::fmt::Debug for SemanticPath {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SemanticPath")
            .field("identity", &self.identity)
            .finish_non_exhaustive()
    }
}

/// Actual cached-analysis provenance and the selected compiler's options.
/// Unknown observations stay None. Workspace IDs are scoped by `coverage.context_id`.
#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct SemanticAnalysisContext {
    /// The root argument used to create this cached analysis, including after focus switches.
    pub root: Option<SemanticPath>,
    /// Directly observed `compile_program` entry argument; unknown for generated workspaces.
    pub entry: Option<SemanticPath>,
    /// Exact selected compiler `options.import_paths`, preserving order and native spelling.
    pub import_dirs: Option<Vec<SemanticPath>>,
    /// Actual selected compiler.meta.workspace, not a scanner-assigned label.
    pub workspace_id: Option<i64>,
}

/// What the session has done with text on this thread: hashes made and bytes they read, and
/// bytes copied to make or share a text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextWork {
    /// Hashes made (`text_hash`).
    pub hashes: usize,
    /// Bytes those hashes read.
    pub hashed_bytes: usize,
    /// Bytes copied to make a document's text or the texts a compile is given.
    pub copied_bytes: usize,
    /// Pieces of text classified for semantic tokens.
    pub classified_pieces: usize,
}

thread_local! {
    static TEXT_WORK: std::cell::Cell<TextWork> = const { std::cell::Cell::new(TextWork {
        hashes: 0,
        hashed_bytes: 0,
        copied_bytes: 0,
        classified_pieces: 0,
    }) };
}

/// The work done on text on this thread so far.
pub(crate) fn text_work() -> TextWork {
    TEXT_WORK.get()
}

/// Counts `bytes` copied into a text.
pub(crate) fn copied(bytes: usize) {
    let mut work = TEXT_WORK.get();

    work.copied_bytes += bytes;
    TEXT_WORK.set(work);
}

/// Counts `pieces` classified for semantic tokens.
pub(crate) fn classified(pieces: usize) {
    let mut work = TEXT_WORK.get();

    work.classified_pieces += pieces;
    TEXT_WORK.set(work);
}

/// The one hash of a text's bytes in this crate, to tell later whether it changed.
pub(crate) fn text_hash(bytes: &[u8]) -> u64 {
    use std::hash::Hasher;
    let mut h = jaic::fxhash::FxHasher::default();
    let mut work = TEXT_WORK.get();

    work.hashes += 1;
    work.hashed_bytes += bytes.len();
    TEXT_WORK.set(work);

    h.write(bytes);
    h.finish()
}

/// A declaration in a compiled file: (path, text of the file, start, end of its name).
pub(crate) type Decl = (String, Arc<str>, usize, usize);

/// What the type checker says about a hover.
pub(crate) struct HoverFacts {
    pub start: usize,
    pub end: usize,
    pub text: String,
    pub layout: Option<IdeLayout>,
    pub decls: Vec<Decl>,
}

/// Compilers kept for reuse: the newest one that checked (what completion falls back to while
/// the text does not parse) and the newest of all. A compile is hundreds of MiB for a large
/// program, so room is made before the next one starts: at most `CACHED` are alive at once,
/// the one being built included.
const CACHED: usize = 2;

/// Compiles of at most this many bytes of source (a file that imports nothing beyond the
/// preload is about a third of this) are small: up to `SMALL_KEPT` of them are kept besides
/// `CACHED`, so another open file that imports little is not compiled again after
/// every edit of the program being typed in.
const SMALL_COST: usize = 1 << 20;

/// Small compiles kept besides `CACHED`.
const SMALL_KEPT: usize = 2;

/// Compiles for another target kept besides those (for code an `#if OS == ...` skipped), the
/// one being built included.
const ALTERNATES: usize = 3;

/// The targets asked, in order, about code the environment's target skips.
pub(crate) const OTHER_TARGETS: [TargetOs; 4] = [
    TargetOs::Linux,
    TargetOs::Windows,
    TargetOs::MacOS,
    TargetOs::Wasm,
];

/// A completed check's source graph and filesystem dependencies, plus what its build metaprogram
/// did: per workspace it created, the files it added with
/// `add_build_file` (canonical keys), how many strings with `add_build_string`, and the module
/// folders its build options add to the import path. Recorded while the metaprogram runs, so
/// computed paths (`tprint`, variables, loops) are known exactly.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct BuildFacts {
    pub programs: Vec<BuiltProgram>,
    /// The metaprogram ran to its end. When it stopped early because a program failed, this is
    /// only what it had done by then.
    pub complete: bool,
    /// Every filesystem source actually checked, including file imports and child workspaces.
    /// Content stamps let discovery invalidate this graph when a source changes.
    pub sources: BTreeMap<PathBuf, u64>,
    pub dependencies: Reads,
    /// A fresh check supersedes the previous graph even when it found the same sources.
    pub checked: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct BuiltProgram {
    pub files: Vec<PathBuf>,
    pub strings: usize,
    pub import_dirs: Vec<PathBuf>,
}

/// The open documents' texts by path, shared so that asking again with the same inputs is
/// known by address alone.
pub(crate) type Buffers = Arc<BTreeMap<PathBuf, Arc<[u8]>>>;

pub(crate) struct Analysis {
    pub compiler: Compiler,
    /// Entry observation belongs to the selected compiler and swaps with it.
    entry: Option<PathBuf>,
    key: u64,
    /// `quick_key` of the inputs last answered from this compile, with those inputs, which
    /// keeps their buffers alive so no other text can take their addresses.
    quick: Option<(u64, Buffers)>,
    /// The target it was compiled for, when not the environment's (see `other_targets`).
    os: Option<TargetOs>,
    /// The program's root file, the module folders searched and the text of every open file it
    /// was compiled from (shared with the compiler's file system, so no copy).
    root: PathBuf,
    dirs: Vec<PathBuf>,
    files: BTreeMap<PathBuf, Arc<[u8]>>,
    /// The paths the compile and the queries since asked about: a buffer outside them can
    /// change without the compile going stale.
    reads: Shared<Reads>,
    /// The compile got far enough to record scopes and names (the text parsed), so its facts
    /// can answer for an edit that left the code before the cursor alone.
    usable: bool,
    /// Bytes of source the compile read (its programs' included): what dropping it would cost
    /// to redo.
    cost: usize,
    /// The program compiled without errors.
    complete: bool,
    /// Compile-time code failed (a trap, or a metaprogram's report): what it would have done
    /// after the failure is unknown, so no edit is made in this compile, which an edit may
    /// well fix. The next compile is made whole.
    ran_failed: bool,
    /// Why it did not: the compiler's first error, then the independent errors the editor
    /// check of the other declarations and bodies found.
    errors: Vec<jaic::diagnostics::Diagnostic>,
    /// The errors of `errors` that the last replacement of each body put there, by the body: the
    /// next replacement of it takes them back, as the facts no longer hold them.
    handed: BTreeMap<jaic::sema::ProcId, Vec<jaic::diagnostics::Diagnostic>>,
    /// Lints found so far, by file.
    lints: BTreeMap<FileId, Vec<jailint::Lint>>,
    /// The syntax diagnostics of the closed workspace files it read (see `Cache::set_syntax`).
    closed_syntax: BTreeMap<PathBuf, Arc<ClosedSyntax>>,
    /// The calls resolved in each open file, made beside the compile (see `Analysis::calls`).
    calls: BTreeMap<PathBuf, Arc<crate::hierarchy::FileCalls>>,
    /// The lifetime summaries of the compiled program, shared by every lint pass over it.
    summaries: jailint::ProgramSummaries,
    /// `errors` with the help worked out when they are rendered (the imports that declare an
    /// unknown name read the standard library, so it waits for the first use).
    enriched: Option<Enriched>,
    /// What the help of an error or warning was when it was worked out, by the diagnostic and
    /// the word it names (`Analysis::suggestion`): an edit that declares or takes away a name
    /// near the word, or makes a type, works it out again (`Analysis::forget_suggestions`).
    suggested: RefCell<jaic::fxhash::HashMap<SuggestionKey, Suggested>>,
    /// `file`'s answers by the path asked for: canonicalizing every compiled file's path for
    /// each request was a quarter of a hover.
    found: RefCell<BTreeMap<PathBuf, Option<FileId>>>,
    /// The workspace's files and their texts, for the folders and the number of sources of the
    /// compiles it was made for (`Analysis::workspace_sources`).
    workspace: RefCell<Option<WorkspaceFiles>>,
    /// The programs the metaprogram built (`compiler_create_workspace`, as a `first.jai` does):
    /// the files they compiled are answered from them (see `focus`).
    others: Vec<Program>,
    /// Set when bodies of one file were replaced since the check: its facts stay in the
    /// compile's own offsets, and queries read them through `at` and `doc_span`.
    edits: edited::EditedFiles,
    /// Whether a declaration was replaced since the check: the compile then holds the new
    /// declaration in a segment of its own, which only the next check of the program puts back
    /// into its file (see `Analysis::declarations_edited`).
    declarations_edited: bool,
    /// Made on a worker for something that waits for it: room is not made by dropping it
    /// until `Cache::unpin`, so a request that needs several programs does not lose the first
    /// while the next one compiles.
    pinned: bool,
    /// Made for work nobody waits for (indexing, the lints of closed files) and not asked for
    /// by a request since: room is made by dropping these first, so that indexing the
    /// workspace does not push out the compiles the open documents are answered from.
    idle: bool,
}

/// What the findings of a file are made from, worked out once for the compile: its errors with
/// their help, and the warnings no comment silences. Reading a file's suppression comments
/// lexes and parses it, so each file must be read once, not once per file asked about.
/// The workspace files of an analysis: the folders asked for, how many sources its compiles
/// had, and the files with the text each was last compiled from.
type WorkspaceFiles = (Vec<PathBuf>, usize, Arc<BTreeMap<PathBuf, Arc<str>>>);

/// An error or warning, as `Analysis::suggestion` keys the help worked out for it.
type SuggestionKey = (
    jaic::diagnostics::Code,
    jaic::source::Span,
    String,
    Vec<(jaic::source::Span, String)>,
);

/// The word a diagnostic names, and the diagnostic with its help (`None`: it has none).
type Suggested = (String, Option<jaic::diagnostics::Diagnostic>);

struct Enriched {
    errors: Vec<jaic::diagnostics::Diagnostic>,
    warnings: Vec<jaic::diagnostics::Diagnostic>,
}

/// A program one compile produced, with what is known of it so far. The answering one lives in
/// `Analysis`'s own fields; the others wait in `Analysis::others`.
struct Program {
    compiler: Compiler,
    entry: Option<PathBuf>,
    complete: bool,
    errors: Vec<jaic::diagnostics::Diagnostic>,
    lints: BTreeMap<FileId, Vec<jailint::Lint>>,
    summaries: jailint::ProgramSummaries,
    enriched: Option<Enriched>,
    /// The bodies replaced in this program since its check (`Analysis::edits` of the one answering).
    edits: edited::EditedFiles,
}

impl From<compile::Checked> for Program {
    fn from(checked: compile::Checked) -> Self {
        let compile::Checked {
            compiler,
            errors,
        } = checked;

        Program {
            compiler,
            // Core does not expose a generated program's selected entry. Never borrow the outer
            // root or infer it from loaded files.
            entry: None,
            complete: errors.is_empty(),
            errors,
            lints: BTreeMap::new(),
            summaries: jailint::ProgramSummaries::new(),
            enriched: None,
            edits: edited::EditedFiles::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::parses::PARSES_KEPT;
    use super::*;

    #[test]
    fn parse_results_are_remembered_by_text() {
        let good = "main :: () { x := 1; }\n";
        let bad = "main :: () { x := ; }\n";

        assert_eq!(parse_error(good), None);
        let at = parse_error(bad);

        assert!(at.is_some());
        // Both are answered from memory now, and more texts than are kept push the oldest out.
        assert_eq!(parse_error(good), None);
        assert_eq!(parse_error(bad), at);

        for n in 0..=PARSES_KEPT {
            assert_eq!(parse_error(&format!("f{n} :: () {{}}\n")), None);
        }

        assert_eq!(parse_error(bad), at);
    }

    /// The workers make lints in a kept analysis: it moves between threads.
    #[test]
    fn analyses_can_be_lent_to_workers() {
        fn send<T: Send>() {
        }

        send::<Analysis>();
    }
}
