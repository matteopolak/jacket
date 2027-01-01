//! Source files of one compile: the file system, loaded and provided texts, path canonicalisation and parse-ahead workers.
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;

use super::modules::{self};
use super::{FileInfo, ModuleId, ScopeId};
use crate::fxhash::{HashMap, HashSet};
use crate::parse_ahead::ParseAhead;
use crate::paths::CanonCache;
use crate::sema::SharedFs;
use crate::source::{FileId, SourceMap, Span};

/// The string literal byte ranges of one source text.
pub(in crate::sema) struct StringRanges {
    pub text: std::sync::Arc<str>,
    pub ranges: Arc<[(usize, usize)]>,
}

/// The source files of one compile.
pub struct SourceState {
    /// The file system sources are read through.
    pub fs: SharedFs,
    /// Real paths already worked out (see [`SourceState::canon`]).
    pub(in crate::sema) canon_cache: CanonCache,
    /// The regular files in each canonical folder asked about (`None`: not listable), so the
    /// real path of a file in it is known without walking its path (see [`SourceState::canon`]).
    pub(in crate::sema) dir_files: RefCell<HashMap<PathBuf, Option<HashSet<std::ffi::OsString>>>>,
    /// The `.jai` files of each folder asked about that call `add_build_string`, sorted by name,
    /// with their text: what a name no scope has is looked for in, as the code a metaprogram
    /// next to the program adds (`SourceState::metaprogram_defining`). Read once per compile, not
    /// once per name.
    pub(in crate::sema) metaprograms: RefCell<HashMap<PathBuf, Vec<(PathBuf, String)>>>,
    /// Worker threads lexing and parsing the files this compile will load (`parse_ahead`).
    pub(in crate::sema) ahead: Option<ParseAhead>,
    pub sources: SourceMap,
    /// The loaded files with their module and scope.
    pub files: Vec<FileInfo>,
    /// Where each loaded file is in `files`, by id and by file scope (`add_file` keeps them).
    file_slots: HashMap<FileId, u32>,
    scope_slots: HashMap<ScopeId, u32>,
    /// Lexical provenance of scoped/generated sources, for relative source loads
    /// and the distribution boundary around library-owned internals.
    pub(crate) origins: HashMap<FileId, FileId>,
    /// The sources jaic wrote itself (`ProgramSource::Generated`), which may import the standard
    /// library's internal modules.
    pub(crate) generated: HashSet<FileId>,
    pub(in crate::sema) file_by_path: HashMap<(PathBuf, ModuleId), modules::FileLoadState>,
    /// Each `#load` declared so far: the file it is in and the canonical path it names.
    pub(in crate::sema) file_loads: HashSet<(FileId, PathBuf)>,
    /// The canonical folders that hold the library's files (`Compiler::library_roots`).
    pub(in crate::sema) library_roots: std::sync::OnceLock<Vec<PathBuf>>,
    /// Whether each source file is the stdlib's, for trap reports (a `#run` can trap often).
    pub(in crate::sema) library_files: RefCell<HashMap<u32, bool>>,
    /// Where the string literals of each source file are, as byte ranges, with the text they were
    /// found in: a file whose text was replaced is worked out again. A `#run` that reports often
    /// asks on every report (`SourceState::reported_span`).
    pub(in crate::sema) string_ranges: RefCell<HashMap<u32, StringRanges>>,
    /// The file a metaprogram's report named, by the path it gave (`SourceState::file_by_path`).
    /// Only found files are kept: the first file with a path never changes, a missing one can
    /// still be loaded.
    pub(in crate::sema) reported_files: RefCell<HashMap<String, FileId>>,
    /// Sources added so far (labels of added strings).
    pub(crate) added: usize,
    /// Body `#import`s already added to their file scope (by statement span).
    pub(in crate::sema) hoisted_imports: HashSet<Span>,
    /// Modules made from `provide_import` texts, by text.
    pub provided_texts: HashMap<String, ModuleId>,
    /// How deeply each `#insert`ed string file is nested in other inserted strings (absent: a
    /// real file). Bounds code that inserts itself (`X :: "#insert X;"`).
    pub(in crate::sema) insert_depth: HashMap<FileId, u32>,
    /// Where each `#insert`ed string file was inserted: the editor shows a declaration in
    /// generated text at the `#insert` that wrote it.
    pub insert_sites: HashMap<FileId, Span>,
    /// The address a debugger names each `#insert`ed string file by (`generated`), kept only
    /// while one is attached.
    pub(in crate::sema) insert_addresses: HashMap<FileId, String>,
    /// The files and strings the program was given, kept in a cross build so the host twin loads
    /// the same program (`sema::host_twin`). Empty otherwise.
    pub(in crate::sema) program_sources: Vec<super::ProgramSource>,
    /// In a host twin: sources its compile-time code added, with the scope a `Code` value named,
    /// waiting for the target compiler to load them too (`sema::host_twin`).
    pub(in crate::sema) twin_outbox: Vec<(super::ProgramSource, Option<super::ScopeId>)>,
    /// Import sites and failed asserts, for tools that attribute a failure to the file that asked
    /// for the code (`sema::import_trace`).
    pub(in crate::sema) import_trace: super::ImportTrace,
    /// The entry file of the unit an export compile writes the records of (canonical): it may
    /// be a standard-library internal unit, which only library code loads otherwise.
    pub(in crate::sema) export_entry: Option<PathBuf>,
    /// What the library files declare that no name has needed yet (`modules::deferred`).
    pub(in crate::sema) outlines: modules::Outlines,
}

impl SourceState {
    /// Record a loaded file.
    pub(in crate::sema) fn add_file(&mut self, info: FileInfo) {
        let slot = self.files.len() as u32;

        self.file_slots.insert(info.id, slot);
        self.scope_slots.insert(info.scope, slot);
        self.outlines.file_loads(info.module);
        self.files.push(info);
    }

    /// The loaded file `id`, if it is one (a string or a generated source is not).
    pub fn file_info(&self, id: FileId) -> Option<&FileInfo> {
        self.file_slots
            .get(&id)
            .map(|&slot| &self.files[slot as usize])
    }

    /// The loaded file whose scope is `scope`.
    pub fn file_of_scope(&self, scope: ScopeId) -> Option<&FileInfo> {
        self.scope_slots
            .get(&scope)
            .map(|&slot| &self.files[slot as usize])
    }

    /// Creates the state for a compile that reads through `fs`.
    pub fn new(fs: SharedFs) -> Self {
        Self {
            fs,
            canon_cache: CanonCache::new(),
            dir_files: RefCell::default(),
            metaprograms: RefCell::default(),
            ahead: None,
            sources: SourceMap::default(),
            files: Vec::default(),
            file_slots: HashMap::default(),
            scope_slots: HashMap::default(),
            origins: HashMap::default(),
            generated: HashSet::default(),
            file_by_path: HashMap::default(),
            file_loads: HashSet::default(),
            library_roots: std::sync::OnceLock::new(),
            library_files: RefCell::default(),
            string_ranges: RefCell::default(),
            reported_files: RefCell::default(),
            added: 0,
            hoisted_imports: HashSet::default(),
            provided_texts: HashMap::default(),
            insert_depth: HashMap::default(),
            insert_sites: HashMap::default(),
            insert_addresses: HashMap::default(),
            program_sources: Vec::default(),
            twin_outbox: Vec::default(),
            import_trace: super::ImportTrace::default(),
            export_entry: None,
            outlines: modules::Outlines::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::filesystem::NativeFs;
    use crate::shared::Lock;

    /// [`NativeFs`] that counts the paths it resolves the slow way.
    struct Counting(Lock<usize>);

    impl modules::FileSystem for Counting {
        fn read(&self, path: &Path) -> Option<Vec<u8>> {
            NativeFs.read(path)
        }

        fn is_file(&self, path: &Path) -> bool {
            NativeFs.is_file(path)
        }

        fn is_dir(&self, path: &Path) -> bool {
            NativeFs.is_dir(path)
        }

        fn canonical_exact(&self, path: &Path) -> Option<PathBuf> {
            self.0.set(self.0.get() + 1);
            NativeFs.canonical_exact(path)
        }

        fn plain_files(&self, dir: &Path) -> Option<Vec<std::ffi::OsString>> {
            NativeFs.plain_files(dir)
        }
    }

    /// The files of one folder are resolved from one resolution of the folder, and the answers
    /// are what `canonicalize` gives, links and a differently spelled name included.
    #[test]
    fn files_in_a_folder_share_one_resolution() {
        let root = std::env::temp_dir().join(format!("jaic-canon-{}", std::process::id()));
        let dir = root.join("lib");

        std::fs::create_dir_all(&dir).unwrap();
        let names = ["a.jai", "b.jai", "c.jai", "d.jai"];

        for name in names {
            std::fs::write(dir.join(name), "").unwrap();
        }

        #[cfg(unix)]
        std::os::unix::fs::symlink(dir.join("a.jai"), dir.join("link.jai")).unwrap();

        let counting = Arc::new(Counting(Lock::new(0)));
        let src = SourceState::new(counting.clone());
        let dir = crate::paths::canonicalize(&dir).unwrap();

        for name in names {
            let path = dir.join(name);

            assert_eq!(src.canon(&path), crate::paths::canonicalize(&path).unwrap());
        }

        assert_eq!(counting.0.get(), 1, "only the folder is resolved");

        let spelled = dir.join("A.JAI");

        assert_eq!(
            src.canon(&spelled),
            crate::paths::canonicalize(&spelled)
                .unwrap_or_else(|_| crate::paths::normalize(&spelled))
        );
        #[cfg(unix)]
        {
            let link = dir.join("link.jai");

            assert_eq!(src.canon(&link), crate::paths::canonicalize(&link).unwrap());
            assert_eq!(src.canon(&link), dir.join("a.jai"));
        }

        std::fs::remove_dir_all(&root).unwrap();
    }
}
