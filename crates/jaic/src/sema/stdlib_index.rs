//! What the standard library's modules declare, worked out once and shared by every compile in
//! the process: the "import it" help of an unknown name or operator reads this instead of
//! opening and parsing the modules (see `crates/jaic/src/sema/mod.rs`).
//!
//! The index is keyed by the stdlib folder and valid while the `FileSystem::stamp` of every
//! path it was built from is unchanged, so editing a stdlib file (or adding one) builds a new
//! one. A file system without stamps gets an index of its own for each compile.
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};

use super::FileSystem;
use super::modules::module_listed;
use crate::ast::{ScopeKind, Stmt, StmtKind};
use crate::fxhash::{HashMap, HashSet};
use crate::lang_items::modules;
use crate::shared::Lock;
use crate::source::FileId;

/// Indexes kept for reuse, of several stdlib folders or of one that changed while compiles use it.
const KEPT: usize = 4;

/// A module and the parameter words of each of its declarations of an operator.
type ModuleHeads = (usize, Vec<Vec<String>>);

/// How many modules import each module.
type Importers = Arc<HashMap<String, u32>>;

/// The paths asked about, and each one's stamp.
type Seen = (HashSet<PathBuf>, Vec<(PathBuf, Option<u64>)>);

/// One standard-library module: `Name.jai` or the folder `Name/module.jai`.
pub(super) struct ModuleEntry {
    /// The name an `#import` writes (`Extensions/Name` for jaic's own modules).
    pub name: String,
    /// The module's entry file, canonicalized, to tell the prelude module from the others.
    entry: PathBuf,
    /// The modules its files `#import`, in order.
    imports: Vec<String>,
}

/// A file of a module, and what its top level exports once it has been parsed.
struct FileEntry {
    module: usize,
    path: PathBuf,
    parsed: OnceLock<Parsed>,
}

enum Parsed {
    /// The names declared where importers see them.
    Names(HashSet<String>),
    /// The file did not parse: any line that looks like a declaration counts.
    Unparsed,
    Unreadable,
}

/// What an index is asked for.
#[derive(Clone, Copy)]
pub(super) enum Wanted<'a> {
    Everything,
    Name(&'a str),
    Operator(&'a str),
}

impl Wanted<'_> {
    /// Whether `text` can declare it.
    fn may_be_in(self, text: &str) -> bool {
        match self {
            Wanted::Everything => true,
            Wanted::Name(name) => text.contains(name),
            Wanted::Operator(op) => text.contains("operator") && text.contains(op),
        }
    }

    fn is_name(self, name: &str) -> bool {
        match self {
            Wanted::Everything => true,
            Wanted::Name(wanted) => wanted == name,
            Wanted::Operator(_) => false,
        }
    }

    fn is_operator(self, op: &str) -> bool {
        match self {
            Wanted::Everything => true,
            Wanted::Name(_) => false,
            Wanted::Operator(wanted) => wanted == op,
        }
    }
}

/// A file of module `module` with an `#import` in it, whose imports were not read.
struct Importing {
    module: usize,
    path: PathBuf,
    /// The names its imports can have (`import_names`), when that shows without lexing it.
    names: Option<Vec<String>>,
}

/// An index that a compile after the one that built it can use.
struct KeptIndex {
    root: PathBuf,
    index: Weak<StdlibIndex>,
    /// Set for the last one asked for under `root`. The others, of the library before an edit
    /// or as another session sees it, stay for as long as a compile uses them.
    held: Option<Arc<StdlibIndex>>,
}

static KEPT_INDEXES: Mutex<Vec<KeptIndex>> = Mutex::new(Vec::new());

/// `StdlibIndex::epoch` of an index built for no epoch.
const NO_EPOCH: u64 = 0;

pub(super) struct StdlibIndex {
    /// Every path the index was built from and its stamp then; `None` when the file system
    /// has no stamps, which makes the index good for the compile that built it only.
    deps: Option<Vec<(PathBuf, u64)>>,
    /// The file system's `stdlib_epoch` it was built for, which it stands for as long as that
    /// does, or `NO_EPOCH`. Another file system's epoch takes it over when the stamps say the
    /// library is the same.
    epoch: AtomicU64,
    modules: Vec<ModuleEntry>,
    by_name: HashMap<String, Vec<usize>>,
    files: Vec<FileEntry>,
    /// Names with a line that looks like a top-level declaration, to the files with one.
    declaring: Declaring,
    /// Operators to the modules that declare them, with the words of each declaration's
    /// parameter list.
    operators: HashMap<String, Vec<ModuleHeads>>,
    /// How many modules import each module, by the modules left out.
    importers: Mutex<HashMap<Vec<usize>, Importers>>,
}

/// An index as one compile sees it: without the module the compile preloads in its place.
pub(in crate::sema) struct StdlibView {
    pub index: Arc<StdlibIndex>,
    excluded: Vec<usize>,
    pub importers: Importers,
}

impl StdlibView {
    pub(super) fn new(
        index: Arc<StdlibIndex>,
        preload: Option<&Path>,
        fs: &dyn FileSystem,
    ) -> Self {
        let preload = preload.map(|p| fs.canonical(p));
        let excluded: Vec<usize> = index
            .modules
            .iter()
            .enumerate()
            .filter(|(_, m)| preload.as_ref().is_some_and(|p| *p == m.entry))
            .map(|(i, _)| i)
            .collect();
        let importers = index.importers_without(&excluded);

        Self {
            index,
            excluded,
            importers,
        }
    }

    /// The module named `name` is there to import.
    pub(super) fn has_module(&self, name: &str) -> bool {
        self.index
            .by_name
            .get(name)
            .is_some_and(|all| all.iter().any(|m| !self.excluded.contains(m)))
    }

    /// Whether module `m` is the one its name stands for: the first of several entries with
    /// that name (a file and a folder) that is not left out.
    fn is_first(&self, m: usize) -> bool {
        !self.excluded.contains(&m)
            && self.index.by_name[&self.index.modules[m].name]
                .iter()
                .find(|other| !self.excluded.contains(other))
                == Some(&m)
    }

    pub(super) fn module_name(&self, m: usize) -> &str {
        &self.index.modules[m].name
    }

    /// The entry file of module `m`.
    pub(super) fn module_entry(&self, m: usize) -> &Path {
        &self.index.modules[m].entry
    }

    /// The modules that export `name`, in no particular order.
    pub(super) fn modules_exporting_name(&self, name: &str, fs: &dyn FileSystem) -> Vec<usize> {
        let mut found: Vec<usize> = Vec::new();

        // A name with other characters is no declaration in the library.
        if !name.chars().all(is_name_char) {
            return found;
        }

        for file in self.index.declaring.files(name) {
            let module = self.index.files[file].module;

            if self.is_first(module)
                && !found.contains(&module)
                && self.index.file_exports(file, name, fs)
            {
                found.push(module);
            }
        }

        found
    }

    /// The modules that declare `operator <op>` and qualify: any, with no `names` to match;
    /// otherwise one of `homes` or one with a declaration whose parameters name every one of
    /// `names`.
    pub(super) fn modules_exporting_operator(
        &self,
        op: &str,
        names: &[String],
        homes: &[String],
    ) -> Vec<usize> {
        if op.is_empty() || op.contains(char::is_whitespace) || op.contains("::") {
            return Vec::new();
        }

        self.index
            .operators
            .get(op)
            .into_iter()
            .flatten()
            .filter(|(m, heads)| {
                self.is_first(*m)
                    && (names.is_empty()
                        || homes.iter().any(|h| *h == self.index.modules[*m].name)
                        || heads
                            .iter()
                            .any(|words| names.iter().all(|n| words.contains(n))))
            })
            .map(|(m, _)| *m)
            .collect()
    }
}

impl StdlibIndex {
    /// The index of the standard library under `stdlib`: one that is kept from an earlier
    /// compile when nothing it was built from changed, else a new one.
    pub(super) fn shared(fs: &dyn FileSystem, stdlib: &Path) -> Arc<Self> {
        let candidates: Vec<Arc<Self>> =
            crate::placement::lock(&KEPT_INDEXES).map_or_default(|kept| {
                kept.iter()
                    .rev()
                    .filter(|kept| kept.root == stdlib)
                    .filter_map(|kept| kept.index.upgrade())
                    .collect()
            });

        let epoch = fs.stdlib_epoch();
        // Reads of files the compile does not count as read: the epoch says when it is stale.
        let quiet = epoch.and_then(|_| fs.untracked());

        if let Some(found) = candidates.into_iter().find(|index| match epoch {
            Some(epoch) if index.epoch.load(Ordering::Relaxed) == epoch => true,
            // Built for another file system's epoch (a session of its own over the same
            // library): the files say whether the library is still the same.
            Some(epoch) => quiet.as_ref().is_some_and(|quiet| {
                let same = index.is_current(&**quiet);

                if same {
                    index.epoch.store(epoch, Ordering::Relaxed);
                }

                same
            }),
            None => index.is_current(fs),
        }) {
            found.hold(stdlib);
            return found;
        }

        // Kept for the compiles after this one: not made among this compile's blocks.
        let built = crate::placement::long_lived(|| {
            let mut built = match &quiet {
                Some(quiet) => Self::build(&**quiet, stdlib, Wanted::Everything),
                None => Self::build(fs, stdlib, Wanted::Everything),
            };

            built.epoch = AtomicU64::new(epoch.unwrap_or(NO_EPOCH));
            Arc::new(built)
        });

        if built.deps.is_some() || epoch.is_some() {
            built.hold(stdlib);
        }

        built
    }

    /// Keeps this index for the next compiles over the library at `root`, in place of the one
    /// kept before it.
    fn hold(self: &Arc<Self>, root: &Path) {
        let Ok(mut kept) = crate::placement::lock(&KEPT_INDEXES) else {
            return;
        };

        crate::placement::long_lived(|| {
            let mut known = false;

            for entry in kept.iter_mut().filter(|entry| entry.root == root) {
                let same = entry.index.as_ptr() == Arc::as_ptr(self);

                known |= same;
                entry.held = same.then(|| self.clone());
            }

            kept.retain(|entry| entry.index.strong_count() > 0);

            if !known {
                kept.push(KeptIndex {
                    root: root.to_path_buf(),
                    index: Arc::downgrade(self),
                    held: Some(self.clone()),
                });
            }
        });

        if kept.len() > KEPT {
            kept.remove(0);
        }
    }

    fn is_current(&self, fs: &dyn FileSystem) -> bool {
        self.deps.as_ref().is_some_and(|deps| {
            deps.iter()
                .all(|(path, stamp)| fs.stamp(path) == Some(*stamp))
        })
    }

    /// An index that answers for `wanted` only, as one of the whole library would. It lexes and
    /// parses the files that can matter to the answer, and searches the text of the others.
    pub(super) fn search(fs: &dyn FileSystem, stdlib: &Path, wanted: Wanted<'_>) -> Self {
        Self::build(fs, stdlib, wanted)
    }

    fn build(fs: &dyn FileSystem, stdlib: &Path, wanted: Wanted<'_>) -> Self {
        let _named = crate::progress::work("indexing the standard library");
        let recorder = Recorder::new(fs);
        let listed = modules_under(&recorder, stdlib, "")
            .into_iter()
            .chain(modules_under(
                &recorder,
                stdlib,
                crate::STDLIB_EXTENSIONS_DIR,
            ))
            .filter(|(m, _)| !modules::INTERNAL.contains(&m.as_str()));
        let mut index = Self {
            deps: None,
            epoch: AtomicU64::new(NO_EPOCH),
            modules: Vec::new(),
            by_name: HashMap::default(),
            files: Vec::new(),
            declaring: Declaring::default(),
            operators: HashMap::default(),
            importers: crate::placement::mutex(HashMap::default()),
        };
        let mut importing: Vec<Importing> = Vec::new();

        for (name, is_dir) in listed {
            let (entry, mut files) = if is_dir {
                let mut files = Vec::new();

                module_files(&recorder, &stdlib.join(&name), &mut files, 0);
                (crate::paths::module_entry(&stdlib.join(&name)), files)
            } else {
                let entry = stdlib.join(format!("{name}.jai"));
                (entry.clone(), vec![entry])
            };
            let module = index.modules.len();
            let mut imports = Vec::new();
            let mut reexported: HashSet<String> = HashSet::default();
            let mut next = 0;

            while let Some(path) = files.get(next).cloned() {
                next += 1;

                let Some(bytes) = recorder.read(&path) else {
                    continue;
                };
                let text = text_of(&bytes);

                if text.contains("#import") {
                    if is_dir {
                        add_reexported(&recorder, stdlib, &text, &mut reexported, &mut files);
                    }

                    if matches!(wanted, Wanted::Everything) {
                        imports.extend(imported_modules(&text));
                    } else {
                        importing.push(Importing {
                            module,
                            path: path.clone(),
                            names: import_names(&text),
                        });
                    }
                }

                if wanted.may_be_in(&text) {
                    index.add_file(module, path, &text, wanted);
                }
            }

            index.by_name.entry(name.clone()).or_default().push(module);
            index.modules.push(ModuleEntry {
                name,
                entry: fs.canonical(&entry),
                imports,
            });
        }

        index.deps = recorder.finish();
        index.declaring.finish();
        index.read_imports(fs, &importing, wanted);
        index
    }

    /// Which modules import each of those that declare `wanted`, which is all their order in the
    /// answer rests on.
    fn read_imports(&mut self, fs: &dyn FileSystem, files: &[Importing], wanted: Wanted<'_>) {
        let mut declaring: Vec<usize> = match wanted {
            Wanted::Everything => return,
            Wanted::Name(name) => self
                .declaring
                .files(name)
                .map(|file| self.files[file].module)
                .collect(),
            Wanted::Operator(op) => self
                .operators
                .get(op)
                .into_iter()
                .flatten()
                .map(|(module, _)| *module)
                .collect(),
        };

        declaring.sort_unstable();
        declaring.dedup();

        // One module needs no order.
        if declaring.len() < 2 {
            return;
        }

        let mut read: HashMap<&Path, Vec<String>> = HashMap::default();

        for module in declaring {
            let name = self.modules[module].name.clone();

            for file in files {
                let known = &self.modules[file.module].imports;

                if known.contains(&name) || file.names.as_ref().is_some_and(|n| !n.contains(&name))
                {
                    continue;
                }

                let imports = read.entry(&file.path).or_insert_with(|| {
                    fs.read(&file.path)
                        .map_or_else(Vec::new, |bytes| imported_modules(&text_of(&bytes)))
                });

                if imports.contains(&name) {
                    self.modules[file.module].imports.push(name.clone());
                }
            }
        }
    }

    fn add_file(&mut self, module: usize, path: PathBuf, text: &str, wanted: Wanted<'_>) {
        let file = self.files.len();
        let mut names: Vec<&str> = Vec::new();
        let mut ops: Vec<&str> = Vec::new();

        eligible_lines(text, |line| {
            let end = line.find(|c: char| !is_name_char(c)).unwrap_or(line.len());

            if end > 0 && wanted.is_name(&line[..end]) && line[end..].trim_start().starts_with(':')
            {
                names.push(&line[..end]);
            }

            if let Some(rest) = line.strip_prefix("operator") {
                ops.extend(operator_texts(rest.trim_start()));
            }
        });
        names.sort_unstable();
        names.dedup();

        for name in names {
            self.declaring.add(name, file);
        }

        ops.retain(|op| wanted.is_operator(op));
        ops.sort_unstable();
        ops.dedup();

        for op in ops {
            let heads = operator_heads(text, op);

            if heads.is_empty() {
                continue;
            }

            let found = self.operators.entry(op.to_string()).or_default();

            match found.last_mut() {
                Some((m, all)) if *m == module => all.extend(heads),
                _ => found.push((module, heads)),
            }
        }

        self.files.push(FileEntry {
            module,
            path,
            parsed: OnceLock::new(),
        });
    }

    /// Whether `file` exports `name`, given that a line of it looks like such a declaration.
    fn file_exports(&self, file: usize, name: &str, fs: &dyn FileSystem) -> bool {
        let entry = &self.files[file];
        let parsed = entry.parsed.get_or_init(|| match fs.read(&entry.path) {
            None => Parsed::Unreadable,
            Some(bytes) => match exported_names(&text_of(&bytes)) {
                Some(names) => Parsed::Names(names),
                None => Parsed::Unparsed,
            },
        });

        match parsed {
            Parsed::Names(names) => names.contains(name),
            Parsed::Unparsed => true,
            Parsed::Unreadable => false,
        }
    }

    /// How many modules, leaving out those in `excluded`, import each module.
    fn importers_without(&self, excluded: &[usize]) -> Importers {
        let mut memo = self
            .importers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        // The index is shared with later compiles, and so is what it remembers.
        crate::placement::long_lived(|| {
            memo.entry(excluded.to_vec())
                .or_insert_with(|| {
                    Arc::new(super::module_rank::count_importers(
                        self.modules
                            .iter()
                            .enumerate()
                            .filter(|(i, _)| !excluded.contains(i))
                            .map(|(_, m)| (m.name.as_str(), m.imports.iter().map(String::as_str))),
                    ))
                })
                .clone()
        })
    }
}

/// Names to the files that declare them, for a library of hundreds of thousands of names: the
/// names are copied end to end into one string, and each (name, file) is a row of numbers, sorted
/// by name, rather than a map entry with a string and a list of its own.
#[derive(Default)]
struct Declaring {
    text: String,
    /// The name's range in `text` and the file, by name and then in the order added.
    rows: Vec<(u32, u32, u32)>,
}

impl Declaring {
    fn add(&mut self, name: &str, file: usize) {
        let start = self.text.len() as u32;

        self.text.push_str(name);
        self.rows.push((start, self.text.len() as u32, file as u32));
    }

    fn name(&self, &(start, end, _): &(u32, u32, u32)) -> &str {
        &self.text[start as usize..end as usize]
    }

    fn finish(&mut self) {
        let mut rows = std::mem::take(&mut self.rows);

        rows.sort_by(|a, b| self.name(a).cmp(self.name(b)));
        rows.shrink_to_fit();
        self.rows = rows;
        self.text.shrink_to_fit();
    }

    /// The files that declare `name`, in the order they were added.
    fn files(&self, name: &str) -> impl Iterator<Item = usize> {
        let first = self.rows.partition_point(|row| self.name(row) < name);

        self.rows[first..]
            .iter()
            .take_while(move |row| self.name(row) == name)
            .map(|&(_, _, file)| file as usize)
    }
}

/// The modules in `stdlib/folder` as (import name, is a folder): `Name` for the stdlib
/// itself (`folder` empty), `folder/Name` below it.
pub(super) fn modules_under(
    fs: &dyn FileSystem,
    stdlib: &Path,
    folder: &str,
) -> Vec<(String, bool)> {
    let dir = stdlib.join(folder);
    let prefix = if folder.is_empty() {
        String::new()
    } else {
        format!("{folder}/")
    };

    fs.list_dir(&dir)
        .into_iter()
        .filter_map(|(entry, is_dir)| {
            module_listed(fs, &dir, &entry, is_dir).map(|m| (format!("{prefix}{m}"), is_dir))
        })
        .collect()
}

/// Adds to `files`, the files of a module, those of the private modules that `text`, one of them,
/// re-exports with `using Name :: #import "internal/...";`: an import of the module names what they
/// declare. `seen` holds the private modules added already.
fn add_reexported(
    fs: &dyn FileSystem,
    stdlib: &Path,
    text: &str,
    seen: &mut HashSet<String>,
    files: &mut Vec<PathBuf>,
) {
    if !text.contains("#import \"internal/") {
        return;
    }

    for line in text.lines() {
        let Some(rest) = line.trim_start().strip_prefix("using ") else {
            continue;
        };
        let Some((_, quoted)) = rest.split_once("#import \"") else {
            continue;
        };
        let Some((name, _)) = quoted.split_once('"') else {
            continue;
        };

        if name.starts_with("internal/") && seen.insert(name.to_string()) {
            module_files(fs, &stdlib.join(name), files, 0);
        }
    }
}

/// The `.jai` files of a module directory, leaving out tests and examples.
fn module_files(fs: &dyn FileSystem, dir: &Path, files: &mut Vec<PathBuf>, depth: usize) {
    if depth > 3 {
        return;
    }

    for (entry, is_dir) in fs.list_dir(dir) {
        let path = dir.join(&entry);

        if is_dir {
            if !matches!(entry.as_str(), "tests" | "examples" | "modules") {
                module_files(fs, &path, files, depth + 1);
            }
        } else if entry.ends_with(".jai") {
            files.push(path);
        }
    }
}

/// A file system that notes the stamp of every path it is asked about, before answering.
struct Recorder<'a> {
    fs: &'a dyn FileSystem,
    seen: Lock<Seen>,
}

impl<'a> Recorder<'a> {
    fn new(fs: &'a dyn FileSystem) -> Self {
        Self {
            fs,
            seen: Lock::default(),
        }
    }

    fn note(&self, path: &Path) {
        let mut seen = self.seen.borrow_mut();

        if seen.0.insert(path.to_path_buf()) {
            seen.1.push((path.to_path_buf(), self.fs.stamp(path)));
        }
    }

    /// The stamps of everything asked about, when the file system has them all.
    fn finish(self) -> Option<Vec<(PathBuf, u64)>> {
        self.seen
            .into_inner()
            .1
            .into_iter()
            .map(|(path, stamp)| stamp.map(|s| (path, s)))
            .collect()
    }
}

impl FileSystem for Recorder<'_> {
    fn read(&self, path: &Path) -> Option<Vec<u8>> {
        self.note(path);
        self.fs.read(path)
    }

    fn is_file(&self, path: &Path) -> bool {
        self.note(path);
        self.fs.is_file(path)
    }

    fn is_dir(&self, path: &Path) -> bool {
        self.note(path);
        self.fs.is_dir(path)
    }

    fn canonical(&self, path: &Path) -> PathBuf {
        self.fs.canonical(path)
    }

    fn list_dir(&self, path: &Path) -> Vec<(String, bool)> {
        self.note(path);
        self.fs.list_dir(path)
    }
}

fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Calls `f` with each line of `text`, trimmed at the start, that is indented at most four
/// spaces and outside a `#scope_file` section (a line-based test, as the declarations of a
/// module start their line).
fn eligible_lines<'a>(text: &'a str, mut f: impl FnMut(&'a str)) {
    let mut file_scope = false;

    for line in text.lines() {
        let trimmed = line.trim_start();

        if trimmed.starts_with("#scope_file") {
            file_scope = true;
        } else if trimmed.starts_with("#scope_export") || trimmed.starts_with("#scope_module") {
            file_scope = trimmed.starts_with("#scope_module");
        } else if !file_scope && line.len() - trimmed.len() <= 4 {
            f(trimmed);
        }
    }
}

/// The operators an `operator` line declares, given what follows the keyword (without
/// leading blanks): the text before a `::`, and none that holds a blank.
fn operator_texts(rest: &str) -> Vec<&str> {
    let Some(first) = rest.find("::") else {
        return Vec::new();
    };

    (0..=first)
        .filter(|&k| rest.is_char_boundary(k) && rest[k..].trim_start().starts_with("::"))
        .map(|k| &rest[..k])
        .filter(|op| !op.is_empty() && !op.contains(char::is_whitespace))
        .collect()
}

/// The words of the parameter list of each `operator <op>` declaration in `text` outside its
/// `#scope_file` sections: the line, and the lines after it up to the opening `{` or `->`,
/// split at everything that is not part of a name.
fn operator_heads(text: &str, op: &str) -> Vec<Vec<String>> {
    let mut heads = Vec::new();
    let mut file_scope = false;
    let mut lines = text.lines();

    while let Some(line) = lines.next() {
        let trimmed = line.trim_start();

        if trimmed.starts_with("#scope_file") {
            file_scope = true;
        } else if trimmed.starts_with("#scope_export") || trimmed.starts_with("#scope_module") {
            file_scope = trimmed.starts_with("#scope_module");
        } else if !file_scope
            && line.len() - trimmed.len() <= 4
            && trimmed
                .strip_prefix("operator")
                .and_then(|rest| rest.trim_start().strip_prefix(op))
                .is_some_and(|rest| rest.trim_start().starts_with("::"))
        {
            let mut head = trimmed.to_string();

            while !head.contains('{') && !head.contains("->") && head.len() < 400 {
                match lines.next() {
                    Some(next) => head.push_str(next),
                    None => break,
                }
            }

            let end = head
                .find("->")
                .or_else(|| head.find('{'))
                .unwrap_or(head.len());
            let mut words: Vec<String> = head[..end]
                .split(|c: char| !is_name_char(c))
                .map(str::to_string)
                .collect();

            words.sort_unstable();
            words.dedup();
            heads.push(words);
        }
    }

    heads
}

/// The names `text` declares for its importers: at its top level (or in a top-level `#if`),
/// outside `#scope_file` and `#scope_module` sections. `None` when it does not parse.
fn exported_names(text: &str) -> Option<HashSet<String>> {
    fn collect(stmts: &[Stmt], exported: &mut bool, names: &mut HashSet<String>) {
        for stmt in stmts {
            match &stmt.kind {
                StmtKind::Scope(kind) => *exported = *kind == ScopeKind::Export,
                StmtKind::Decl(decl) if *exported => {
                    names.extend(decl.names.iter().map(|n| n.name.as_str().to_string()));
                }
                StmtKind::StaticIf(boxed) => {
                    let crate::ast::StaticIfStmt {
                        then_branch,
                        else_branch,
                        ..
                    } = &**boxed;
                    let (mut then_exported, mut else_exported) = (*exported, *exported);

                    collect(then_branch, &mut then_exported, names);
                    collect(else_branch, &mut else_exported, names);
                }
                _ => {}
            }
        }
    }

    let file = crate::parser::parse_file(FileId(u32::MAX), text).ok()?;
    let mut names = HashSet::default();

    collect(&file.stmts, &mut true, &mut names);
    Some(names)
}

/// `bytes` as text. Checking it whole first is several times faster than replacing what is not
/// UTF-8 piece by piece, and all of the library is.
fn text_of(bytes: &[u8]) -> Cow<'_, str> {
    std::str::from_utf8(bytes).map_or_else(|_| String::from_utf8_lossy(bytes), Cow::Borrowed)
}

/// Every name that an `#import` of `text` can have, those in comments and strings included.
/// `None` when one is not written `#import "Name"` or `#import,word "Name"`.
fn import_names(text: &str) -> Option<Vec<String>> {
    let mut names: Vec<String> = Vec::new();

    // Looking for one character is several times faster than for a word.
    for (at, _) in text.match_indices('#') {
        let Some(mut rest) = text[at..].strip_prefix("#import") else {
            continue;
        };

        while let Some(flag) = rest.strip_prefix(',') {
            rest = flag.trim_start_matches(is_name_char);
        }

        let (name, _) = rest
            .trim_start_matches([' ', '\t'])
            .strip_prefix('"')?
            .split_once('"')?;

        if name.contains('\\') {
            return None;
        }

        if !names.iter().any(|n| n == name) {
            names.push(name.to_string());
        }
    }

    Some(names)
}

/// The modules `#import "Name"` names in `text`, found from its tokens.
fn imported_modules(text: &str) -> Vec<String> {
    if !text.contains("#import") {
        return Vec::new();
    }

    let Ok(tokens) = crate::lexer::lex(FileId(u32::MAX), text) else {
        return Vec::new();
    };

    crate::project::scan_directives(&tokens, tokens.literals())
        .into_iter()
        .filter_map(|link| match link.source {
            crate::project::LinkSource::Import(crate::ast::ImportSource::Module(name)) => {
                Some(name.to_string())
            }
            _ => None,
        })
        .collect()
}

mod target;

pub(in crate::sema) use target::only_elsewhere;

#[cfg(test)]
mod tests;
