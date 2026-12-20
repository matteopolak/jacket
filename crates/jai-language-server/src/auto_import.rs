//! Auto-import completion: names the document cannot see yet, each with the `#import` or
//! `#load` that brings it in as an additional edit (TypeScript-style auto-imports).
//!
//! Three sources, all matched case-insensitively by prefix:
//! - **Standard-library modules** (and `Extensions/<Name>`): their exported top-level names.
//!   Indexed once per stdlib folder, on first use.
//! - **The project's modules**: the `modules/` folder next to the entry file and next to the
//!   project root, `[project] import_path`, and the environment's import paths. A module
//!   there hides a stdlib module of the same name, as for the compiler.
//! - **The project's other files**: declarations of `.jai` files under the project folder that
//!   the program does not load yet get `#load "relative/path.jai";` into the document; files
//!   it already loads offer their names with no edit.
//!
//! Every file is scanned from tokens (`exports.rs`) and cached by path: files on disk until a
//! watched-file or save notification names them, open documents by a hash of their text.
//! Folder listings are cached until a file is created or deleted under them.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

use jaic::fxhash::HashMap;
use jaic::sema::ModuleRanking;
use jaic::target::TargetOs;

use crate::exports::{self, Decl, FileScan, Visibility};
use crate::model::CompletionKind;
use crate::project::{self};
use crate::semantic::Environment;
use crate::session::Session;

mod aliases;
mod index_fs;
mod items;
mod module_index;
mod names;
mod prefetch;
mod programs;
mod run_entry;
mod stdlib_reader;
mod stdlib_store;
mod workspace_scanner;

pub(crate) use run_entry::BuiltBy;
pub(crate) use stdlib_reader::{StdlibReader, Wake};
use workspace_scanner::Scans;
pub(crate) use workspace_scanner::WorkspaceScanner;

/// The most auto-import items one completion offers.
pub(crate) const MAX_ITEMS: usize = 50;

/// The most overload signatures one item's documentation shows.
const MAX_OVERLOADS: usize = 4;

/// Characters to type before auto-import items are offered.
pub(crate) const MIN_PREFIX: usize = 2;

/// The most files one load graph (a program's or a module's) follows.
const MAX_LOADED: usize = 4000;

use jaic::project::TREE_SKIPPED as SKIPPED_FOLDERS;

/// A module and the names it exports.
pub(crate) struct Module {
    /// As imported: `Basic`, `Extensions/Uuid`.
    name: String,
    only_os: Option<Vec<String>>,
    decls: Vec<Decl>,
    /// What its files `#import`, as the paths written.
    imports: BTreeSet<String>,
    /// The module file (`dir/Name.jai` or `dir/Name/module.jai`) and the files its `#load`s
    /// reach, which this was read from: an edit to any of them makes it stale.
    file: PathBuf,
    files: BTreeSet<PathBuf>,
    /// The folder it was found in and the prefix its name has there (`Extensions/`).
    dir: PathBuf,
    prefix: String,
}

/// The modules of a folder. Each is shared, so one that an edit made stale is read again
/// without reading the rest. The stdlib's are shared between sessions too
/// (`module_index::SharedStdlib`).
type Modules = Arc<Vec<Arc<Module>>>;

/// The modules of a folder, and the files that changed since they were read.
#[derive(Clone)]
struct ModuleCache {
    modules: Modules,
    stale: BTreeSet<PathBuf>,
}

/// What the module folders of a program depend on: the root, the workspace folders that bound
/// the search, and the project configuration in force. A change of any of them is a different
/// key, so no entry has to be cleared by hand when they change.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ImportKey {
    pub(crate) root: PathBuf,
    pub(crate) folders: Vec<PathBuf>,
    pub(crate) config: Option<PathBuf>,
}

/// The files a program reaches, `None` when that is not known.
type Reach = Option<Rc<BTreeSet<PathBuf>>>;

#[derive(Clone, Default)]
pub(crate) struct Index {
    /// Module folders found for a program root (`modules.rs`), with the files they were read from,
    /// by everything the answer depends on besides those files.
    pub(crate) import_dirs: BTreeMap<ImportKey, (Vec<PathBuf>, Vec<PathBuf>)>,
    /// Each completed program's source graph and build metaprogram facts (`semantic::BuildFacts`),
    /// by its canonical path. Where a metaprogram has an entry here, discovery follows it
    /// instead of reading the metaprogram's text.
    pub(crate) builds: BTreeMap<PathBuf, crate::semantic::BuildFacts>,
    source_graphs_dirty: BTreeSet<PathBuf>,
    /// The dirty files that appeared or went away: a build that listed a folder above one may
    /// have found a different file.
    source_graphs_topology: BTreeSet<PathBuf>,
    /// The runs whose files changed since, with those files (see `Sources::built_by`).
    pub(crate) stale_source_graphs: BTreeMap<PathBuf, BTreeSet<PathBuf>>,
    /// The build files run to see what they build, with a hash of everything they were run
    /// from: a metaprogram is run again only after that changes.
    pub(crate) probed: BTreeMap<PathBuf, u64>,
    /// Module lists. A file that changes makes stale only the modules read from it, which are
    /// made again when the list is next asked for.
    stdlib: Option<(PathBuf, ModuleCache)>,
    /// Complete modules retained across interrupted warm-ups. Partial lists never escape.
    warming: BTreeMap<(PathBuf, String), Arc<Module>>,
    /// A warm-up read every module index to the end and no module appeared or went since, so
    /// a request finds the lists made (see `Session::auto_import_items`).
    pub(crate) warm: bool,
    /// How the stdlib modules rank for suggestion, for the module list it was worked out from.
    ranking: Option<(Modules, ModuleRanking)>,
    module_dirs: BTreeMap<PathBuf, ModuleCache>,
    /// Direct loaders of each file under a folder, as of `graph_epoch` and the files given.
    graphs: BTreeMap<PathBuf, (u64, Vec<PathBuf>, project::LoaderGraph)>,
    /// Moves on whenever a file changes or the compiler records new build facts: what the
    /// workspace's entry programs are worked out from.
    epoch: u64,
    /// Moves on whenever a file's `#load`s are not what the last scan of it saw.
    graph_epoch: u64,
    /// The files `changed` was called for since `take_changed_files`.
    changed_files: BTreeSet<PathBuf>,
    loads_dirty: BTreeSet<PathBuf>,
    /// The `#load` paths each file had when it was last scanned.
    loads_seen: HashMap<PathBuf, Vec<String>>,
    /// Scans of files read from the environment, with the file's stamp from before the read
    /// (what a shared module list is checked against).
    files: Scans,
    /// Scans of open documents, with the hash of the text scanned.
    open: HashMap<PathBuf, (u64, Arc<FileScan>)>,
    /// The `#import` paths of files read only to count them (the standard library's, whose
    /// full scans are not kept), by the file's stamp before the read.
    import_lists: HashMap<PathBuf, (Option<u64>, Rc<Vec<String>>)>,
    /// The files each entry's program reaches (`Sources::reach_of`), as of the epoch they were
    /// worked out at; `None` when a build metaprogram that has not run could add more.
    reach: BTreeMap<PathBuf, (u64, Reach)>,
    /// The programs a workspace folder holds beside its entries (`Sources::workspace_programs`),
    /// as of the epoch they were worked out at.
    programs: BTreeMap<PathBuf, (u64, Rc<Vec<PathBuf>>)>,
    /// The program last found to reach each file, tried first the next time.
    attributed: BTreeMap<PathBuf, PathBuf>,
    /// The `.jai` files on disk under each walked folder.
    walked: BTreeMap<PathBuf, Rc<Vec<PathBuf>>>,
    /// Settings files that did not read, with the problem last reported for each.
    reported: BTreeMap<PathBuf, String>,
    /// Messages for the client not sent yet, with the settings file one is about.
    pending: Vec<(Option<PathBuf>, String)>,
    /// Log lines for the client not sent yet.
    logs: Vec<String>,
    /// The settings read for each config directory, with a hash of the text they were read from.
    /// `None` for a file that does not read or has problems.
    pub(crate) configs: BTreeMap<PathBuf, (u64, Option<Rc<jacket_config::Loaded>>)>,
    /// What `config::load` answered for a folder, and the `config_epoch` it did: settings files
    /// are read again only after one may have changed.
    pub(crate) config_memo: BTreeMap<PathBuf, (u64, ConfigAnswer)>,
    /// Counts what may have changed a settings file or the view of one (see `config_changed`).
    pub(crate) config_epoch: u64,
    /// The last answer `config::load` gave, with its folder and epoch.
    pub(crate) config_last: Option<(PathBuf, u64, ConfigAnswer)>,
}

/// What `config::load` found above a folder.
pub(crate) type ConfigAnswer = Result<Option<Rc<jacket_config::Loaded>>, crate::config::Broken>;

impl Index {
    /// A settings file, or what the session shows of one, may have changed.
    pub(crate) fn config_changed(&mut self) {
        self.config_epoch += 1;
    }

    pub(crate) fn epoch(&self) -> u64 {
        self.epoch
    }

    /// The files that changed since the last call, for work that keeps what it made of the
    /// others.
    pub(crate) fn take_changed_files(&mut self) -> BTreeSet<PathBuf> {
        std::mem::take(&mut self.changed_files)
    }

    /// The settings file `path` does not read: tell the client once per distinct problem, unless
    /// it shows the file's own diagnostics (see `Session::take_messages`).
    pub(crate) fn bad_config(&mut self, path: &Path, problem: &str) {
        if self.reported.get(path).is_some_and(|p| p == problem) {
            return;
        }

        self.reported
            .insert(path.to_path_buf(), problem.to_string());
        self.pending.push((
            Some(path.to_path_buf()),
            format!(
                "{}: {problem}. Diagnostics that depend on it are off until it is fixed.",
                path.display()
            ),
        ));
    }

    /// The settings file `path` parses (again): a later problem is news.
    pub(crate) fn good_config(&mut self, path: &Path) {
        self.reported.remove(path);
    }

    /// A log line for the client, sent every time.
    pub(crate) fn log(&mut self, line: &str) {
        self.logs.push(line.to_string());
    }

    /// Log lines for the client, once.
    pub(crate) fn take_logs(&mut self) -> Vec<String> {
        std::mem::take(&mut self.logs)
    }

    /// A message for the client, sent once.
    pub(crate) fn notify(&mut self, message: String) {
        self.pending.push((None, message));
    }

    /// Messages for the client, once, with the settings file each is about.
    pub(crate) fn take_messages(&mut self) -> Vec<(Option<PathBuf>, String)> {
        std::mem::take(&mut self.pending)
    }

    /// Replace compiler-observed build edges and invalidate closures derived from older edges.
    pub(crate) fn record_builds(&mut self, builds: BTreeMap<PathBuf, crate::semantic::BuildFacts>) {
        self.stale_source_graphs
            .retain(|root, _| builds.get(root) == self.builds.get(root));
        self.builds = builds;
        self.epoch += 1;
        self.graph_epoch += 1;
        self.graphs.clear();
        self.import_dirs.clear();
    }

    /// Keeps `scan` of the file `path` (a key), made from the text the file had at `stamp`.
    fn keep_scan(&mut self, path: &Path, stamp: Option<u64>, scan: Arc<FileScan>) {
        self.note_loads(path, &scan);
        self.files.insert(path.to_path_buf(), (stamp, scan));
    }

    /// `scan` is the latest of `path`: when its `#load`s differ from the scan before, the loader
    /// graphs are out of date.
    fn note_loads(&mut self, path: &Path, scan: &FileScan) {
        self.loads_dirty.remove(path);
        let same = self.loads_seen.get(path).is_some_and(|seen| {
            seen.len() == scan.loads.len()
                && seen.iter().zip(&scan.loads).all(|(a, b)| *a == b.path)
        });

        if !same {
            self.loads_seen.insert(
                path.to_path_buf(),
                scan.loads.iter().map(|l| l.path.clone()).collect(),
            );
            self.graph_epoch += 1;
        }
    }

    pub(crate) fn retained_scans_under(&self, dir: &Path) -> usize {
        self.files.keys().filter(|p| p.starts_with(dir)).count()
    }

    /// `path` changed: its scan and the module index it is part of are stale.
    pub(crate) fn changed(&mut self, path: &Path) {
        self.epoch += 1;
        self.changed_files.insert(path.to_path_buf());

        if path.extension().is_some_and(|e| e == "toml") {
            self.config_changed();
        }

        self.source_graphs_dirty.insert(path.to_path_buf());

        if path.extension().is_some_and(|e| e == "jai") {
            self.loads_dirty.insert(path.to_path_buf());
        }

        self.files.remove(path);
        self.import_lists.remove(path);
        self.warming
            .retain(|_, module| !module.files.contains(path));
        self.import_dirs
            .retain(|_, (_, deps)| !deps.iter().any(|d| d == path));

        if let Some((dir, cache)) = &mut self.stdlib
            && path.starts_with(dir)
        {
            cache.stale.insert(path.to_path_buf());
        }

        for (dir, cache) in &mut self.module_dirs {
            if path.starts_with(dir) {
                cache.stale.insert(path.to_path_buf());
            }
        }
    }

    /// The text of `path` changed, and what decides the programs and the files they reach (see
    /// `shape_kept`) did not: only what is made of the text itself is stale.
    pub(crate) fn changed_text(&mut self, path: &Path) {
        self.changed_files.insert(path.to_path_buf());
        self.files.remove(path);
        self.import_lists.remove(path);
        self.warming
            .retain(|_, module| !module.files.contains(path));
        self.import_dirs
            .retain(|_, (_, deps)| !deps.iter().any(|d| d == path));

        if let Some((dir, cache)) = &mut self.stdlib
            && path.starts_with(dir)
        {
            cache.stale.insert(path.to_path_buf());
        }

        for (dir, cache) in &mut self.module_dirs {
            if path.starts_with(dir) {
                cache.stale.insert(path.to_path_buf());
            }
        }
    }

    /// `path` was created or deleted: listings of the folders above it are stale too.
    pub(crate) fn created_or_deleted(&mut self, path: &Path) {
        self.changed(path);
        self.config_changed();
        self.source_graphs_topology.insert(path.to_path_buf());
        self.warm = false;
        self.warming.clear();
        // A folder of modules may have appeared or gone.
        self.import_dirs.clear();
        self.walked.retain(|dir, _| !path.starts_with(dir));
        // A module may have appeared or gone in the folders above it; the other files' keys
        // and the loaders found among the files may be different too.
        self.module_dirs.retain(|dir, _| !path.starts_with(dir));

        if self
            .stdlib
            .as_ref()
            .is_some_and(|(dir, _)| path.starts_with(dir))
        {
            self.stdlib = None;
        }

        self.graphs.clear();
        self.graph_epoch += 1;
    }
}

/// What in a source file decides which programs there are and which files they reach: the
/// lines that name a directive, a build call, `main` or a test. Words are matched, not
/// understood, so an edit that mentions one of them is taken to change the shape.
const SHAPE_WORDS: &[&str] = &[
    "#load",
    "#import",
    "#run",
    "#insert",
    "#assert",
    "#scope",
    "#module",
    "#program",
    "#placeholder",
    "add_build",
    "import_path",
    "main",
    "test",
];

/// The lines of `text` that mention one of [`SHAPE_WORDS`].
pub(crate) fn shape_lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .filter(|line| SHAPE_WORDS.iter().any(|word| line.contains(word)))
}

/// Whether editing `old` into `new` left the lines that decide the programs and what they
/// reach as they were: only the lines the edit touched are read, unless the file computes
/// programs at compile time.
pub(crate) fn shape_kept(old: &str, new: &str) -> bool {
    // A file that builds programs decides them by what it computes, not by the lines that say
    // so: any edit of it may change them.
    if old.contains("add_build") {
        return false;
    }

    let (old, new) = (old.as_bytes(), new.as_bytes());
    let front = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let back = old[front..]
        .iter()
        .rev()
        .zip(new[front..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    // The touched lines, whole.
    let start = old[..front]
        .iter()
        .rposition(|&b| b == b'\n')
        .map_or(0, |at| at + 1);
    let end = |text: &[u8]| {
        let from = text.len() - back;

        text[from..]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(text.len(), |at| from + at)
    };
    let (old, new) = (&old[start..end(old)], &new[start..end(new)]);

    match (std::str::from_utf8(old), std::str::from_utf8(new)) {
        (Ok(old), Ok(new)) => shape_lines(old).eq(shape_lines(new)),
        _ => false,
    }
}

/// Where a name comes from.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Source {
    /// A file the program loads already: no edit.
    Loaded(PathBuf),
    /// A project file to `#load`.
    Load(PathBuf),
    /// A module to `#import`.
    Import(String),
}

/// What the document's program is made of.
struct Program {
    /// The entry file the program is compiled from.
    root: PathBuf,
    /// Every file the entry loads (the document included).
    closure: Rc<BTreeSet<PathBuf>>,
    /// The folder whose other files may be loaded.
    dir: PathBuf,
    /// The project's entry files: never offered for `#load`.
    entries: BTreeSet<PathBuf>,
    /// `[project] entry` that exist, when no entry's loads reach the document: one of
    /// them may build it in a way only running it shows (a computed path).
    unattributed: Vec<PathBuf>,
    /// Folders of user modules, searched in order.
    module_dirs: Vec<PathBuf>,
    os: TargetOs,
    stdlib: Option<PathBuf>,
}

/// An open file's text, and its document when it is Jai source, whose syntax is shared.
#[derive(Clone, Copy)]
pub(crate) struct Open<'a> {
    pub(crate) text: &'a str,
    pub(crate) document: Option<&'a crate::session::Document>,
}

/// Files as the server sees them: open documents over the environment's file system.
/// Made for one request: the file system is taken not to change while it lives.
pub(crate) struct Sources<'a> {
    /// Only transactional background scans may return partial results.
    stoppable: bool,
    /// The workspace may run its metaprograms (`Session::trusted`): where they add module
    /// folders is then what they recorded, not what their text appears to say.
    pub(crate) trusted: bool,
    pub(crate) env: &'a Environment,
    pub(crate) open: HashMap<PathBuf, Open<'a>>,
    /// `canonical_key` of the paths asked about, each a few file system calls: the session's,
    /// kept between requests (`Session::keys`).
    keys: &'a jaic::paths::CanonCache,
    /// Where the stdlib's module list is kept between runs of the server, when it is.
    store: Option<&'a Path>,
    /// `closure` of the files asked about; see `Sources::closure`.
    closures: RefCell<HashMap<PathBuf, Rc<BTreeSet<PathBuf>>>>,
    /// While the stdlib's modules are read for sharing: what they were read from.
    recording: RefCell<Option<Recorded>>,
    /// The scans the workspace scanner is making, used once it is done (see `Sources::scanned`).
    scans: Option<Arc<OnceLock<Scans>>>,
}

/// The paths a module list was read from (keys, with their stamps), the options asked for
/// (import paths and Preload by root), and whether anything else went into it.
/// The options a module list depends on: import paths, Preload and the target (which decides the
/// files a `#load` under `#if OS == ...` brings in).
type AskedOptions = (Vec<PathBuf>, Option<PathBuf>, crate::exports::Target);

#[derive(Default)]
struct Recorded {
    stamps: HashMap<PathBuf, Option<u64>>,
    options: BTreeMap<PathBuf, AskedOptions>,
    /// An open document or a build's facts were read: the list is this session's own.
    own: bool,
}

impl Session {
    /// The open documents and lint configurations over the file system of `env`.
    pub(crate) fn sources<'a>(&'a self, env: &'a Environment) -> Sources<'a> {
        let keys = &self.keys;
        let open = self
            .documents
            .iter()
            .map(|(u, d)| {
                let open = Open {
                    text: d.text.as_ref(),
                    document: Some(d),
                };

                (u, open)
            })
            .chain(self.saved_configs.iter().map(|(u, text)| {
                let open = Open {
                    text: text.as_str(),
                    document: None,
                };

                (u, open)
            }))
            .map(|(u, open)| (memo_key(keys, env, Path::new(u.path())), open))
            .collect();

        Sources {
            open,
            scans: self.workspace_scanner.borrow().scans(),
            trusted: self.trusted(),
            ..Sources::bare(env, keys, self.index_store.as_deref())
        }
    }
}

impl<'a> Sources<'a> {
    /// The file system of `env` alone, with no open document.
    fn bare(
        env: &'a Environment,
        keys: &'a jaic::paths::CanonCache,
        store: Option<&'a Path>,
    ) -> Self {
        Sources {
            stoppable: false,
            trusted: false,
            env,
            open: HashMap::default(),
            keys,
            store,
            closures: RefCell::default(),
            recording: RefCell::default(),
            scans: None,
        }
    }
}

pub(crate) fn memo_key(keys: &jaic::paths::CanonCache, env: &Environment, path: &Path) -> PathBuf {
    keys.get_or_insert_with(path, |path| canonical_key(env, path))
}

pub(crate) fn hash(text: &str) -> u64 {
    crate::semantic::text_hash(text.as_bytes())
}

/// Filesystem identity for index keys, including unsaved or not-yet-created files.
/// Existing ancestors establish alias identity; spelling and case are otherwise preserved.
pub(crate) fn canonical_key(env: &Environment, path: &Path) -> PathBuf {
    let canonical = env.fs.canonical(path);

    if canonical != project::normalize(path) || env.fs.is_file(path) || env.fs.is_dir(path) {
        return jaic::paths::identity_spelling(&canonical);
    }

    for parent in path.ancestors().skip(1) {
        if env.fs.is_dir(parent) {
            let suffix = path.strip_prefix(parent).expect("ancestor prefix");

            return jaic::paths::identity_spelling(
                &jaic::paths::file_identity(&*env.fs, parent).join(suffix),
            );
        }
    }

    jaic::paths::identity_spelling(&canonical)
}

impl Sources<'_> {
    fn stopped(&self) -> bool {
        self.stoppable && jaic::interrupt::should_stop()
    }

    pub(crate) fn key(&self, path: &Path) -> PathBuf {
        memo_key(self.keys, self.env, path)
    }

    /// While recording, `key` was read from the file system (`open`: from an open document).
    fn note(&self, key: &Path, open: bool) {
        if let Some(recorded) = self.recording.borrow_mut().as_mut() {
            if open {
                recorded.own = true;
            } else if !recorded.stamps.contains_key(key) {
                recorded
                    .stamps
                    .insert(key.to_path_buf(), self.env.fs.stamp(key));
            }
        }
    }

    /// While recording, `key` was read as of `stamp`.
    fn note_stamp(&self, key: &Path, stamp: Option<u64>) {
        if let Some(recorded) = self.recording.borrow_mut().as_mut()
            && !recorded.stamps.contains_key(key)
        {
            recorded.stamps.insert(key.to_path_buf(), stamp);
        }
    }

    /// While recording, something besides files and options went in.
    fn note_own(&self) {
        if let Some(recorded) = self.recording.borrow_mut().as_mut() {
            recorded.own = true;
        }
    }

    /// The compiler options for `root`.
    pub(crate) fn options(&self, root: &Path) -> jaic::sema::Options {
        let options = (self.env.options)(root);

        if let Some(recorded) = self.recording.borrow_mut().as_mut() {
            recorded.options.insert(
                root.to_path_buf(),
                (
                    options.import_paths.clone(),
                    options.preload.clone(),
                    crate::exports::Target::of(&options),
                ),
            );
        }

        options
    }

    pub(crate) fn read(&self, path: &Path) -> Option<String> {
        if self.stopped() {
            return None;
        }

        let key = self.key(path);
        let open = self.open.get(&key);

        self.note(&key, open.is_some());

        match open {
            Some(open) => Some(open.text.to_string()),
            None => self
                .env
                .fs
                .read(path)
                .map(|b| String::from_utf8_lossy(&b).into_owned()),
        }
    }

    pub(crate) fn is_file(&self, path: &Path) -> bool {
        let key = self.key(path);
        let open = self.open.contains_key(&key);

        self.note(&key, open);
        open || self.env.fs.is_file(path)
    }

    /// Whether an open document lies under `key`.
    fn open_under(&self, key: &Path) -> bool {
        self.open.keys().any(|p| p.starts_with(key) && *p != key)
    }

    pub(crate) fn is_dir(&self, path: &Path) -> bool {
        let key = self.key(path);
        let open = self.open_under(&key);

        self.note(&key, open);
        open || self.env.fs.is_dir(path)
    }

    /// Entries of `dir` (name, is a folder): on disk and open documents below it.
    fn list_dir(&self, dir: &Path) -> Vec<(String, bool)> {
        if self.stopped() {
            return Vec::new();
        }

        let key = self.key(dir);

        self.note(&key, self.open_under(&key));
        let mut entries: BTreeSet<(String, bool)> = self.env.fs.list_dir(dir).into_iter().collect();

        for open in self.open.keys() {
            if let Ok(rest) = open.strip_prefix(&key) {
                let mut parts = rest.iter();

                if let Some(first) = parts.next() {
                    entries.insert((first.to_string_lossy().into_owned(), parts.next().is_some()));
                }
            }
        }

        entries.into_iter().collect()
    }

    /// The `#import` paths of `path`, for a file whose full scan is not worth keeping: the
    /// standard library's modules are listed by their shared module list, so a program that
    /// loads one only needs its imports counted.
    pub(super) fn imports_only(&self, index: &mut Index, path: &Path) -> Rc<Vec<String>> {
        let key = self.key(path);

        if !self.open.contains_key(&key) {
            if let Some((stamp, imports)) = index.import_lists.get(&key) {
                self.note_stamp(&key, *stamp);
                return imports.clone();
            }

            let held = index.files.contains_key(&key);
            let scan = self.scan_keyed(index, &key);
            let imports = Rc::new(
                scan.imports
                    .iter()
                    .map(|i| i.path.clone())
                    .collect::<Vec<_>>(),
            );

            if !held
                && !self.stopped()
                && let Some((stamp, _)) = index.files.remove(&key)
            {
                index.import_lists.insert(key, (stamp, imports.clone()));
            }

            return imports;
        }

        let scan = self.scan_keyed(index, &key);

        Rc::new(scan.imports.iter().map(|i| i.path.clone()).collect())
    }

    pub(crate) fn scan(&self, index: &mut Index, path: &Path) -> Arc<FileScan> {
        self.scan_keyed(index, &self.key(path))
    }

    /// `scan` of a path that is already a key (what `project_files` lists), which costs no
    /// file system calls to know.
    fn scan_keyed(&self, index: &mut Index, path: &Path) -> Arc<FileScan> {
        if self.stopped() {
            return Arc::default();
        }

        let open = self.open.contains_key(path);

        if open {
            self.note(path, true);
        }

        if let Some(&Open {
            text,
            document,
        }) = self.open.get(path)
        {
            let kept = index.open.get(path);

            // An open document's scan is its own, made once: the one kept is it or is not.
            if let (Some(document), Some((_, scan))) = (document, kept)
                && Arc::ptr_eq(document.scan(), scan)
            {
                return scan.clone();
            }

            let h = hash(text);

            if document.is_none()
                && let Some((seen, scan)) = kept
                && *seen == h
            {
                return scan.clone();
            }

            let scan = match document {
                Some(document) => document.scan().clone(),
                None => Arc::new(exports::scan(text)),
            };

            index.note_loads(path, &scan);
            index.open.insert(path.to_path_buf(), (h, scan.clone()));

            return scan;
        }

        if let Some((stamp, scan)) = index.files.get(path) {
            // The scan is as old as its stamp, whatever the file is now.
            self.note_stamp(path, *stamp);
            return scan.clone();
        }

        // Stamped before the read, so a change in between shows as a different stamp later.
        let stamp = self.env.fs.stamp(path);

        self.note_stamp(path, stamp);

        if let Some(scan) = self.scanned(path, stamp) {
            index.keep_scan(path, stamp, scan.clone());
            return scan;
        }

        let text = self.read(path);

        if self.stopped() {
            return Arc::default();
        }

        let scan = Arc::new(text.map(|text| exports::scan(&text)).unwrap_or_default());

        index.keep_scan(path, stamp, scan.clone());
        scan
    }

    /// The scan the workspace scanner made of `path` (a key), if the file's stamp is still
    /// `stamp`, the one it was made at.
    /// A request that reads the project waits for the scanner instead of scanning here too
    /// (requests are held back until it is done; this covers any other reader).
    fn scanned(&self, path: &Path, stamp: Option<u64>) -> Option<Arc<FileScan>> {
        let scans = self.scans.as_ref()?;
        let scans = if self.stoppable {
            scans.get()?
        } else {
            scans.wait()
        };
        let (made_at, scan) = scans.get(path)?;

        (*made_at == stamp).then(|| scan.clone())
    }
}
