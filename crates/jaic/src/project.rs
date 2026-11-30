//! Project structure shared by the tools that read a Jai project without compiling all of it:
//! where a project's base folder is, which `#load`/`#import` directives a file writes, which files a program's `#load`s
//! reach, and which root file a source file is compiled from.
//!
//! The language server and the linter both build on this; neither walks
//! `#load`s itself. See `docs/compiler/project.md`.
//!
//! - [`project_base`]: the folder a project is based in (settings are in the `jacket-config` crate).
//! - [`scan_directives`] / [`directive_links`]: `#load` and `#import` found from tokens.
//! - [`import_paths`]: the one module search order; [`resolve_program`] adds the root a file
//!   is compiled from, [`module_import`] how a program imports a module file.
//! - [`ProjectFs`]: the files a walk sees (the disk, or an editor's open buffers over it).
//! - [`load_closure`]: every file a root reaches through `#load`.
//! - [`resolve_root`]: the file a source file belongs to, with [`RootOptions`] choosing the
//!   rules (the linter's and the language server's differ on purpose).
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::ast::ImportSource;
use crate::lexer::{P, Tok, Token};
use crate::paths::normalize;

/// The base folder of the project holding `file`: where the nearest `jacket.toml` is, else the
/// innermost of the workspace `folders` that holds `file`.
pub fn project_base(
    config_dir: Option<&Path>,
    folders: &[PathBuf],
    file: &Path,
) -> Option<PathBuf> {
    config_dir.map(Path::to_path_buf).or_else(|| {
        folders
            .iter()
            .filter(|f| file.starts_with(f))
            .max_by_key(|f| f.as_os_str().len())
            .cloned()
    })
}

// Import paths

/// The module search path of a program whose main file is in `main_dir`, in the order `jaic`
/// searches it:
///
/// 1. `main_dir/modules`, the folder next to the main file;
/// 2. `configured`, the `[project] import_path` folders of the project's `jacket.toml`, already
///    joined onto the folder holding it (`jacket_config::Project::import_dirs`);
/// 3. `extra`, in order: `-import_dir` folders, and whatever else a tool adds;
/// 4. `stdlib`, last.
///
/// A folder that is listed twice (compared as normalised paths) keeps its first place. Folders
/// that do not exist stay in the list: the compiler skips them, and a tool that needs only the
/// existing ones filters with [`existing_dirs`]. This is the one place the order is decided;
/// the command line, `jailint`, the language server and the playground all call it.
pub fn import_paths(
    main_dir: &Path,
    configured: &[PathBuf],
    extra: &[PathBuf],
    stdlib: &Path,
) -> Vec<PathBuf> {
    let mut seen = BTreeSet::new();

    std::iter::once(main_dir.join("modules"))
        .chain(configured.iter().cloned())
        .chain(extra.iter().cloned())
        .chain(std::iter::once(stdlib.to_path_buf()))
        .filter(|dir| seen.insert(normalize(dir)))
        .collect()
}

/// Put `dirs` into `paths`, a list an environment built with [`import_paths`] (its own `modules`
/// folder first, the standard library last): where `import_paths` would put `extra`, before the
/// last path, skipping one already there. A tool whose environment owns the base list (the
/// language server) adds what it found about the project this way, and the result is what
/// `import_paths(main_dir, &[], &(existing middle ++ dirs), stdlib)` returns.
pub fn add_import_dirs(paths: &mut Vec<PathBuf>, dirs: &[PathBuf]) {
    let at = paths.len().saturating_sub(1);
    let mut seen: BTreeSet<PathBuf> = paths.iter().map(|p| normalize(p)).collect();
    let fresh: Vec<PathBuf> = dirs
        .iter()
        .filter(|d| seen.insert(normalize(d)))
        .cloned()
        .collect();

    paths.splice(at..at, fresh);
}

/// The folders of `dirs` that exist in `fs`, keyed by it, without repeats. An empty path is
/// no folder (a caller without a standard library passes one to [`import_paths`]).
pub fn existing_dirs(fs: &dyn ProjectFs, dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut seen = BTreeSet::new();

    dirs.iter()
        .filter(|dir| !dir.as_os_str().is_empty())
        .map(|dir| fs.key(dir))
        .filter(|dir| fs.is_dir(dir) && seen.insert(dir.clone()))
        .collect()
}

/// What a tool knows about a project besides the file system: the settings and the folders
/// its caller added.
#[derive(Clone, Debug)]
pub struct ProgramInputs {
    /// `[project] import_path` of the nearest `jacket.toml`, as absolute folders.
    pub configured: Vec<PathBuf>,
    /// Folders added by the caller, searched after `configured`.
    pub extra: Vec<PathBuf>,
    /// The folders each dependency's own files search, from its `[package] import_path`.
    pub packages: Vec<crate::sema::PackageImports>,
    pub stdlib: PathBuf,
}

impl ProgramInputs {
    /// The inputs of the program whose main file is `main`. A file inside a standard library
    /// (a folder with a prelude) is analysed against that library; any other file against
    /// `default_stdlib`. Folders beyond those are set on the result. Every tool decides the library here, so they agree on which one a file
    /// is compiled with.
    pub fn for_file(fs: &dyn crate::sema::FileSystem, main: &Path, default_stdlib: &Path) -> Self {
        Self {
            configured: Vec::new(),
            extra: crate::paths::library_import_dir(main).into_iter().collect(),
            packages: Vec::new(),
            stdlib: crate::enclosing_stdlib(fs, main, default_stdlib)
                .unwrap_or_else(|| default_stdlib.to_path_buf()),
        }
    }
}

/// A root and the module search path it is compiled with.
#[derive(Clone, Debug)]
pub struct Program {
    pub root: Root,
    pub import_dirs: Vec<PathBuf>,
    /// The folders each package's own files search besides `import_dirs`.
    pub packages: Vec<crate::sema::PackageImports>,
    /// The standard library it is compiled against.
    pub stdlib: PathBuf,
}

impl Program {
    /// The main file of the program.
    pub fn path(&self) -> &Path {
        self.root.path()
    }
}

impl Root {
    /// The folder whose `modules` folder is searched first: the main file's folder, or for a
    /// module the import folder holding it.
    pub fn main_dir(&self) -> PathBuf {
        match self {
            Root::Module {
                dir, ..
            } => dir.clone(),
            Root::Program(p) => p.parent().map(Path::to_path_buf).unwrap_or_default(),
        }
    }
}

/// The module search path `root` is compiled with (see [`import_paths`]); a module's own
/// import folder comes first among the extras, so that it finds its siblings.
pub fn program_for(root: Root, inputs: &ProgramInputs) -> Program {
    let mut extra = Vec::new();

    if let Root::Module {
        dir, ..
    } = &root
    {
        extra.push(dir.clone());
    }

    extra.extend(inputs.extra.iter().cloned());
    let import_dirs = import_paths(&root.main_dir(), &inputs.configured, &extra, &inputs.stdlib);

    Program {
        root,
        import_dirs,
        packages: inputs.packages.clone(),
        stdlib: inputs.stdlib.clone(),
    }
}

/// The program `file` belongs to and the import folders it is compiled with: [`resolve_root`]
/// then [`program_for`]. The file system carries the live text of an editor's open buffers.
pub fn resolve_program(
    fs: &dyn ProjectFs,
    file: &Path,
    options: &RootOptions,
    inputs: &ProgramInputs,
    cache: &mut LoadCache,
) -> Program {
    program_for(resolve_root(fs, file, options, cache), inputs)
}

/// How a program imports the module file `root`: the `#import` line and the folder to put
/// that program in. A module file is `<dir>/Name/module.jai` or `<dir>/Name.jai` with `dir`
/// at or above it on `import_dirs` (`Extensions/SIMD` for a nested one); a file that declares
/// `#module_parameters` is any root, imported by path. `key` spells paths the way the caller's
/// file system does.
pub fn module_import(
    root: &Path,
    import_dirs: &[PathBuf],
    declares_parameters: bool,
    key: &dyn Fn(&Path) -> PathBuf,
) -> Option<(String, PathBuf)> {
    root.file_name()?;
    let nested = crate::paths::is_module_entry(root);
    let module = if nested {
        root.parent()?.to_path_buf()
    } else {
        root.with_extension("")
    };
    let module = key(&module);

    for dir in import_dirs {
        if let Ok(rest) = module.strip_prefix(key(dir))
            && !rest.as_os_str().is_empty()
            && (nested || rest.components().count() == 1)
        {
            let name = rest
                .components()
                .map(|c| c.as_os_str().to_str())
                .collect::<Option<Vec<_>>>()?
                .join("/");
            return Some((format!("#import \"{name}\";"), dir.clone()));
        }
    }

    declares_parameters.then(|| {
        let path = root.to_str()?;

        Some((
            format!("#import,file \"{path}\";"),
            root.parent()?.to_path_buf(),
        ))
    })?
}

// Directives

/// What a directive brings in.
#[derive(Clone, Debug)]
pub enum LinkSource {
    /// `#load "path"`, relative to the loading file.
    Load(String),
    /// `#import "Name"`, `#import,file "x.jai"`, `#import,dir "x"`.
    Import(ImportSource),
}

/// A `#load` or `#import` directive and the string it names.
#[derive(Clone, Debug)]
pub struct DirectiveLink {
    /// Byte range from the directive to the end of its string literal.
    pub directive: Range<usize>,
    /// Byte range of the string literal, quotes included.
    pub string: Range<usize>,
    pub source: LinkSource,
    /// The file it names, normalised, when that is known from the file's folder alone: a
    /// `#load`, `#import,file` or `#import,dir`. A module needs the import paths. Filled by
    /// [`directive_links`], not by [`scan_directives`].
    pub target: Option<PathBuf>,
}

/// The `#load` and `#import` directives of a token stream (found from tokens, so they work
/// while the text does not parse). `#import,string` is no link and is skipped.
pub fn scan_directives(tokens: &[Token]) -> Vec<DirectiveLink> {
    let mut out = Vec::new();

    for (i, token) in tokens.iter().enumerate() {
        let Tok::Directive(name) = &token.tok else {
            continue;
        };
        let load = match name.as_str() {
            "load" => true,
            "import" => false,
            _ => continue,
        };
        // `#import,file "x"`: comma-separated flags before the string.
        let mut at = i + 1;
        let mut flag = None;

        while let (Some(Tok::Punct(P::Comma)), Some(Tok::Ident(f))) = (
            tokens.get(at).map(|t| &t.tok),
            tokens.get(at + 1).map(|t| &t.tok),
        ) {
            flag.get_or_insert(f.as_str().to_string());
            at += 2;
        }

        let Some(Token {
            tok: Tok::Str(bytes),
            span,
            ..
        }) = tokens.get(at)
        else {
            continue;
        };
        let path = String::from_utf8_lossy(bytes).into_owned();
        let source = if load {
            LinkSource::Load(path)
        } else {
            LinkSource::Import(match flag.as_deref() {
                Some("file") => ImportSource::File(path.into()),
                Some("dir") => ImportSource::Dir(path.into()),
                Some("string") => continue,
                _ => ImportSource::Module(path.into()),
            })
        };

        out.push(DirectiveLink {
            directive: token.span.start as usize..span.end as usize,
            string: span.start as usize..span.end as usize,
            source,
            target: None,
        });
    }

    out
}

/// The directives of the file `file` with text `text`, targets resolved against its folder.
/// Text that does not lex has none.
pub fn directive_links(file: &Path, text: &str) -> Vec<DirectiveLink> {
    let Ok(tokens) = crate::lexer::lex(crate::source::FileId(0), text) else {
        return Vec::new();
    };
    let mut links = scan_directives(&tokens);

    resolve_targets(&mut links, file.parent().unwrap_or(Path::new(".")));
    links
}

/// Fill the `target` of `links` for a file in `dir`.
pub fn resolve_targets(links: &mut [DirectiveLink], dir: &Path) {
    for link in links {
        link.target = match &link.source {
            LinkSource::Load(path) => Some(normalize(&dir.join(path))),
            LinkSource::Import(ImportSource::File(path) | ImportSource::Dir(path)) => {
                Some(normalize(&dir.join(&**path)))
            }
            LinkSource::Import(_) => None,
        };
    }
}

// Files

/// The files a project walk sees. [`DiskFs`] is the disk; an editor puts its open buffers over
/// it and may cache what it scanned.
pub trait ProjectFs {
    /// The identity of `path` in the walk (the disk resolves links); equal files have equal keys.
    fn key(&self, path: &Path) -> PathBuf {
        path.to_path_buf()
    }

    /// The text of the file at `path`, or `None` when it cannot be read.
    fn read(&self, path: &Path) -> Option<String>;

    /// Whether `path` is a file.
    fn is_file(&self, path: &Path) -> bool;

    /// Whether `path` is a folder.
    fn is_dir(&self, path: &Path) -> bool;

    /// Names directly inside `dir`, and whether each is a folder.
    fn list_dir(&self, dir: &Path) -> Vec<(String, bool)>;

    /// The files `file` `#load`s, keyed, whether or not they exist. `file` is a key itself:
    /// [`reachable_loads`] and [`build_loader_graph`] pass nothing else.
    fn loads(&self, file: &Path) -> Vec<PathBuf> {
        let Some(text) = self.read(file) else {
            return Vec::new();
        };

        directive_links(file, &text)
            .into_iter()
            .filter(|l| matches!(l.source, LinkSource::Load(_)))
            .filter_map(|l| l.target)
            .map(|t| self.key(&t))
            .collect()
    }

    /// The files a program that includes `file` also includes: its existing `#load`s. An
    /// editor adds what a build metaprogram compiles.
    fn edges(&self, file: &Path) -> Vec<PathBuf> {
        self.loads(file)
            .into_iter()
            .filter(|t| self.is_file(t))
            .collect()
    }

    /// The direct loaders of each file under `folder` (see [`build_loader_graph`]) when this
    /// file system keeps them between calls and knows they are current. An editor that asks
    /// for a program after every keystroke answers from a graph it rebuilds only when a
    /// `#load` changes, instead of reading every `#load` of the tree again.
    fn loader_graph(&self, _folder: &Path) -> Option<LoaderGraph> {
        None
    }

    /// The `.jai` files under `folder`, for [`LoaderSearch::Tree`].
    fn project_files(&self, folder: &Path) -> Vec<PathBuf> {
        let mut files = Vec::new();
        let mut pending = vec![(folder.to_path_buf(), 0usize)];

        while let Some((dir, depth)) = pending.pop() {
            for (name, is_dir) in self.list_dir(&dir) {
                if files.len() >= MAX_TREE_FILES {
                    return files;
                }

                let path = dir.join(&name);

                if is_dir {
                    if depth < MAX_TREE_DEPTH
                        && !name.starts_with('.')
                        && !TREE_SKIPPED.contains(&name.as_str())
                    {
                        pending.push((path, depth + 1));
                    }
                } else if name.ends_with(".jai") {
                    files.push(self.key(&path));
                }
            }
        }

        files
    }
}

/// For each file, the files under a folder that `#load` it.
pub type LoaderGraph = Rc<BTreeMap<PathBuf, Vec<PathBuf>>>;

/// The most `.jai` files a [`ProjectFs::project_files`] walk collects, and how deep it goes.
pub const MAX_TREE_FILES: usize = 4000;

/// The deepest folder level a project walk descends to.
pub const MAX_TREE_DEPTH: usize = 8;

/// Folders a project walk skips besides hidden ones (module folders are indexed as modules).
pub const TREE_SKIPPED: &[&str] = &["modules", "node_modules", "target", "build", "bin"];

/// The disk, with links resolved in keys.
pub struct DiskFs;

impl ProjectFs for DiskFs {
    fn key(&self, path: &Path) -> PathBuf {
        let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        crate::paths::file_identity(&crate::sema::NativeFs, &absolute)
    }

    fn read(&self, path: &Path) -> Option<String> {
        std::fs::read_to_string(path).ok()
    }

    fn is_file(&self, path: &Path) -> bool {
        path.is_file()
    }

    fn is_dir(&self, path: &Path) -> bool {
        path.is_dir()
    }

    fn list_dir(&self, dir: &Path) -> Vec<(String, bool)> {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return Vec::new();
        };

        entries
            .flatten()
            .map(|e| {
                (
                    e.file_name().to_string_lossy().into_owned(),
                    e.path().is_dir(),
                )
            })
            .collect()
    }
}

/// Files reachable from `root` through [`ProjectFs::edges`], not `root` itself unless a cycle
/// loads it back; at most `limit` files are followed.
pub fn reachable_loads(fs: &dyn ProjectFs, root: &Path, limit: usize) -> BTreeSet<PathBuf> {
    let mut seen = BTreeSet::new();
    let mut pending = vec![fs.key(root)];

    while let Some(file) = pending.pop() {
        for target in fs.edges(&file) {
            let target = fs.key(&target);

            if seen.len() < limit && seen.insert(target.clone()) {
                pending.push(target);
            }
        }
    }

    seen
}

/// `root` and every file its `#load`s reach (a program's files).
pub fn load_closure(fs: &dyn ProjectFs, root: &Path, limit: usize) -> BTreeSet<PathBuf> {
    let mut seen = reachable_loads(fs, root, limit.saturating_sub(1));

    seen.insert(fs.key(root));
    seen
}

// Roots

/// What a source file is compiled as.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Root {
    /// A module: its entry file, the name to import it by and the directory holding it.
    Module {
        entry: PathBuf,
        name: String,
        dir: PathBuf,
    },
    /// A program compiled from this file.
    Program(PathBuf),
}

/// The file name of the stub that imports a module root (see [`module_root_stub`]).
pub const MODULE_ROOT_STUB: &str = ".jacket-module-root.jai";

/// Where the stub importing a module root lives: in `dir`, the import folder holding the module,
/// so it counts as part of that library (it may import the library's private sources). The file
/// is virtual: the tool serves [`module_root_stub_text`] for the path.
pub fn module_root_stub(dir: &Path) -> PathBuf {
    dir.join(MODULE_ROOT_STUB)
}

/// The text of the stub: the `import` line (`#import "Name";`) and nothing else.
pub fn module_root_stub_text(import: &str) -> String {
    format!("{import}\n")
}

impl Root {
    /// For a module, the stub file that imports it and the stub's text.
    pub fn module_stub(&self) -> Option<(PathBuf, String)> {
        match self {
            Root::Module {
                name,
                dir,
                ..
            } => Some((
                module_root_stub(dir),
                module_root_stub_text(&format!("#import \"{name}\";")),
            )),
            Root::Program(_) => None,
        }
    }

    /// The main file, or the entry file of a module.
    pub fn path(&self) -> &Path {
        match self {
            Root::Module {
                entry, ..
            } => entry,
            Root::Program(p) => p,
        }
    }
}

/// Where [`resolve_root`] looks for the files that `#load` a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoaderSearch {
    /// The `.jai` files in the file's folder and this many folders above it (itself included).
    Nearby {
        levels: usize,
    },
    /// Every `.jai` file under `folder` (or under the file's folder when `None`), through
    /// [`ProjectFs::project_files`].
    Tree {
        folder: Option<PathBuf>,
    },
}

/// How [`resolve_root`] picks among several files that load a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TieBreak {
    /// The loader that no other loader loads; ties go to the first path. The linter's rule.
    Outermost,
    /// Climb: the `module.jai` first, then the shallowest path, then the first by name, and
    /// repeat from the chosen loader until nothing loads it. The language server's rule, which
    /// gives a file the same owner however it is reached.
    ModuleFirstShallowest,
}

/// The choices [`resolve_root`] makes.
#[derive(Clone, Debug)]
pub struct RootOptions {
    /// Import folders (the standard library last): a file in one is a module. `None` does not
    /// look for modules at all.
    pub import_dirs: Option<Vec<PathBuf>>,
    pub search: LoaderSearch,
    pub tie_break: TieBreak,
}

impl RootOptions {
    /// The linter's rules: modules by import folder and `module.jai`, loaders nearby (three
    /// levels), the outermost loader wins.
    pub fn linter(import_dirs: Vec<PathBuf>) -> RootOptions {
        RootOptions {
            import_dirs: Some(import_dirs),
            search: LoaderSearch::Nearby {
                levels: LINTER_LOADER_LEVELS,
            },
            tie_break: TieBreak::Outermost,
        }
    }

    /// The language server's rules: no module detection (a module's parts are found by their
    /// loader), loaders anywhere under `folder`, climbing with `module.jai` first.
    pub fn language_server(folder: Option<PathBuf>) -> RootOptions {
        RootOptions {
            import_dirs: None,
            search: LoaderSearch::Tree {
                folder,
            },
            tie_break: TieBreak::ModuleFirstShallowest,
        }
    }
}

/// How far above a file the linter looks for a program that loads it.
pub const LINTER_LOADER_LEVELS: usize = 3;

/// Loaded-file sets by loader, kept between calls for the same [`ProjectFs`].
#[derive(Default)]
pub struct LoadCache {
    reached: BTreeMap<PathBuf, BTreeSet<PathBuf>>,
}

impl LoadCache {
    fn reached(&mut self, fs: &dyn ProjectFs, file: &Path) -> &BTreeSet<PathBuf> {
        self.reached
            .entry(file.to_path_buf())
            .or_insert_with(|| reachable_loads(fs, file, usize::MAX))
    }
}

/// The root `file` (a key of `fs`) is compiled as: the module whose `module.jai` loads it, the
/// module it is the entry of, the program that loads it, or itself as a program.
pub fn resolve_root(
    fs: &dyn ProjectFs,
    file: &Path,
    options: &RootOptions,
    cache: &mut LoadCache,
) -> Root {
    if let Some(import_dirs) = &options.import_dirs
        && let Some(module) = enclosing_module(fs, file, import_dirs, cache)
            .or_else(|| loading_module(fs, file, import_dirs, cache))
            .or_else(|| {
                // Only a workspace's main program may set program parameters, so a file that
                // does is a program wherever it lives (a test beside the module it imports).
                let program = !crate::paths::is_module_entry(file)
                    && fs
                        .read(file)
                        .is_some_and(|text| sets_program_parameters(&text));
                module_of(fs, file, import_dirs).filter(|_| !program)
            })
    {
        return module;
    }

    match enclosing_program(fs, file, &options.search, options.tie_break, cache) {
        Some(program) => Root::Program(program),
        None => Root::Program(file.to_path_buf()),
    }
}

/// Whether `text` has an `#import` with a non-empty second argument list, as in
/// `#import "M"()(X = 1)`. Found from tokens, so it works while the text does not parse.
pub fn sets_program_parameters(text: &str) -> bool {
    let Ok(tokens) = crate::lexer::lex(crate::source::FileId(0), text) else {
        return false;
    };
    let is =
        |at: usize, p: P| matches!(tokens.get(at).map(|t| &t.tok), Some(Tok::Punct(q)) if *q == p);
    let group_end = |open: usize| {
        let mut depth = 0usize;

        (open..tokens.len()).find(|&at| {
            if is(at, P::LParen) {
                depth += 1;
            } else if is(at, P::RParen) {
                depth -= 1;
            }

            depth == 0
        })
    };

    scan_directives(&tokens).iter().any(|link| {
        let Some(string) = tokens
            .iter()
            .position(|t| t.span.end as usize == link.string.end)
        else {
            return false;
        };

        is(string + 1, P::LParen)
            && group_end(string + 1)
                .is_some_and(|end| is(end + 1, P::LParen) && !is(end + 2, P::RParen))
    })
}

/// The module `file` is the entry of, if it is one: `module.jai`, or a file directly in an
/// import directory.
pub fn module_of(fs: &dyn ProjectFs, file: &Path, import_dirs: &[PathBuf]) -> Option<Root> {
    let mut dirs: Vec<_> = import_dirs.iter().map(|dir| fs.key(dir)).collect();

    dirs.sort_by_key(|dir| std::cmp::Reverse(dir.components().count()));

    for dir in dirs {
        if let Ok(relative) = file.strip_prefix(&dir) {
            // Below an import folder, a `modules` folder is the folder of a program beside it,
            // and the modules in it are that program's: they import their siblings.
            let (dir, relative) = crate::paths::innermost_modules_folder(&dir, relative);
            let name = if crate::paths::is_module_entry(&relative) {
                relative.parent()?.to_path_buf()
            } else {
                relative.with_extension("")
            };

            return Some(Root::Module {
                entry: file.to_path_buf(),
                name: crate::paths::module_key(&name),
                dir,
            });
        }
    }

    let dir = file.parent()?;

    if crate::paths::is_module_entry(file) {
        return Some(Root::Module {
            entry: file.to_path_buf(),
            name: dir.file_name()?.to_string_lossy().into_owned(),
            dir: dir.parent()?.to_path_buf(),
        });
    }

    let in_import_dir = import_dirs.iter().any(|d| fs.key(d) == dir)
        || dir.file_name().is_some_and(|n| n == "modules");

    in_import_dir.then(|| Root::Module {
        entry: file.to_path_buf(),
        name: file
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        dir: dir.to_path_buf(),
    })
}

/// For a file that is not a module entry: the module whose `module.jai` (in the file's folder or
/// above it) `#load`s it.
pub fn enclosing_module(
    fs: &dyn ProjectFs,
    file: &Path,
    import_dirs: &[PathBuf],
    cache: &mut LoadCache,
) -> Option<Root> {
    for dir in file.parent()?.ancestors() {
        let entry = crate::paths::module_entry(dir);

        if !fs.is_file(&entry) {
            continue;
        }

        let entry = fs.key(&entry);

        return if cache.reached(fs, &entry).contains(file) {
            module_of(fs, &entry, import_dirs)
        } else {
            None
        };
    }

    None
}

/// The module under one of `import_dirs` that reaches `file` through `#load`, for a file in no
/// module's folder: a module can load shared parts from elsewhere in its library
/// (`stdlib/internal/android-toolchain/x.jai`, loaded by `stdlib/Android/Toolchain/module.jai`).
/// The first such module entry in path order wins.
pub fn loading_module(
    fs: &dyn ProjectFs,
    file: &Path,
    import_dirs: &[PathBuf],
    cache: &mut LoadCache,
) -> Option<Root> {
    for dir in import_dirs {
        let dir = fs.key(dir);

        if !file.starts_with(&dir) {
            continue;
        }

        let enclosed = file
            .parent()?
            .ancestors()
            .take_while(|at| at.starts_with(&dir))
            .any(|at| fs.is_file(&crate::paths::module_entry(at)));

        if enclosed {
            return None;
        }

        let mut entries = Vec::new();
        let mut pending = vec![dir.clone()];

        while let Some(at) = pending.pop() {
            for (name, is_dir) in fs.list_dir(&at) {
                if !is_dir || name.starts_with('.') {
                    continue;
                }

                let sub = at.join(&name);
                let entry = crate::paths::module_entry(&sub);

                if fs.is_file(&entry) {
                    entries.push(fs.key(&entry));
                }

                pending.push(sub);
            }
        }

        entries.sort();

        for entry in entries {
            if cache.reached(fs, &entry).contains(file) {
                return module_of(fs, &entry, import_dirs);
            }
        }
    }

    None
}

/// The program that `#load`s `file`, found as `search` and `tie_break` say; `None` when nothing
/// loads it.
pub fn enclosing_program(
    fs: &dyn ProjectFs,
    file: &Path,
    search: &LoaderSearch,
    tie_break: TieBreak,
    cache: &mut LoadCache,
) -> Option<PathBuf> {
    match tie_break {
        TieBreak::Outermost => {
            let loaders = match search {
                LoaderSearch::Nearby {
                    levels,
                } => nearby_loaders(fs, file, *levels, cache),
                LoaderSearch::Tree {
                    folder,
                } => tree_loaders(fs, file, folder.as_deref(), cache),
            };
            outermost(&loaders, cache)
        }
        TieBreak::ModuleFirstShallowest => {
            let root = climb(&gather_loaders(fs, file, search), file);
            (root != file).then_some(root)
        }
    }
}

/// The `.jai` files under `folder` (the file's folder when `None`) that reach `file`.
fn tree_loaders(
    fs: &dyn ProjectFs,
    file: &Path,
    folder: Option<&Path>,
    cache: &mut LoadCache,
) -> Vec<PathBuf> {
    let Some(folder) = folder.or(file.parent()) else {
        return Vec::new();
    };
    let mut candidates = fs.project_files(folder);

    candidates.sort();
    candidates.retain(|c| c != file && cache.reached(fs, c).contains(file));
    candidates
}

/// The `.jai` files near `file` that reach it through `#load`, nearest folder first.
fn nearby_loaders(
    fs: &dyn ProjectFs,
    file: &Path,
    levels: usize,
    cache: &mut LoadCache,
) -> Vec<PathBuf> {
    let mut loaders = Vec::new();
    let Some(parent) = file.parent() else {
        return loaders;
    };

    for dir in parent.ancestors().take(levels) {
        let mut candidates: Vec<PathBuf> = fs
            .list_dir(dir)
            .into_iter()
            .map(|(name, _)| dir.join(name))
            .filter(|p| p.extension().is_some_and(|e| e == "jai") && fs.is_file(p))
            .map(|p| fs.key(&p))
            .filter(|p| p != file)
            .collect();

        candidates.sort();

        for c in candidates {
            if cache.reached(fs, &c).contains(file) {
                loaders.push(c);
            }
        }
    }

    loaders
}

/// Of `loaders`, the first that none of the others reaches (else the first).
fn outermost(loaders: &[PathBuf], cache: &mut LoadCache) -> Option<PathBuf> {
    loaders
        .iter()
        .find(|l| {
            !loaders
                .iter()
                .any(|o| o != *l && cache.reached.get(o).is_some_and(|set| set.contains(*l)))
        })
        .or(loaders.first())
        .cloned()
}

/// Direct loaders of each file under the search area, the tree's way.
fn gather_loaders(fs: &dyn ProjectFs, file: &Path, search: &LoaderSearch) -> LoaderGraph {
    let folder = match search {
        LoaderSearch::Tree {
            folder,
        } => folder
            .clone()
            .or_else(|| file.parent().map(Path::to_path_buf)),
        LoaderSearch::Nearby {
            levels,
        } => file
            .parent()
            .and_then(|p| p.ancestors().take(*levels).last())
            .map(Path::to_path_buf),
    };
    let Some(folder) = folder else {
        return LoaderGraph::default();
    };

    fs.loader_graph(&folder)
        .unwrap_or_else(|| Rc::new(build_loader_graph(fs, &fs.project_files(&folder))))
}

/// The direct loaders of each file that `files` `#load`.
pub fn build_loader_graph(
    fs: &dyn ProjectFs,
    files: &[PathBuf],
) -> BTreeMap<PathBuf, Vec<PathBuf>> {
    let mut loaders: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();

    for f in files {
        for target in fs.loads(f) {
            loaders.entry(fs.key(&target)).or_default().push(f.clone());
        }
    }

    loaders
}

/// The loader order of preference for [`TieBreak::ModuleFirstShallowest`].
fn preference(candidate: &Path) -> (bool, usize, PathBuf) {
    (
        !crate::paths::is_module_entry(candidate),
        candidate.components().count(),
        candidate.to_path_buf(),
    )
}

fn climb(loaders: &BTreeMap<PathBuf, Vec<PathBuf>>, file: &Path) -> PathBuf {
    let mut root = file.to_path_buf();
    let mut visited = BTreeSet::from([root.clone()]);

    while let Some(found) = loaders.get(&root).and_then(|candidates| {
        candidates
            .iter()
            .filter(|c| !visited.contains(*c))
            .min_by_key(|c| preference(c))
            .cloned()
    }) {
        visited.insert(found.clone());
        root = found;
    }

    root
}

// Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str, files: &[(&str, &str)]) -> PathBuf {
        // Nested so the linter's search two folders up never reaches the shared temporary folder.
        let base = std::env::temp_dir().join(format!("jaic-project-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let dir = base.join("outer").join("root");

        for (path, text) in files {
            let path = dir.join(path);

            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }

        DiskFs.key(&dir)
    }

    #[test]
    fn base_and_entries() {
        let folders = [PathBuf::from("/w"), PathBuf::from("/w/inner")];

        assert_eq!(
            project_base(None, &folders, Path::new("/w/inner/a.jai")),
            Some(PathBuf::from("/w/inner"))
        );
        assert_eq!(
            project_base(Some(Path::new("/w/p")), &folders, Path::new("/w/p/a.jai")),
            Some(PathBuf::from("/w/p"))
        );
        assert_eq!(project_base(None, &folders, Path::new("/x/a.jai")), None);
    }

    #[test]
    fn directives_with_flags_and_targets() {
        let text = "#import \"Basic\"; B :: #import,file \"b.jai\"; #load \"x/../y.jai\"; #import,string \"x :: 1;\"; #import,dir \"d\";";
        let found = directive_links(Path::new("/p/a.jai"), text);

        assert_eq!(found.len(), 4);
        assert!(
            matches!(&found[0].source, LinkSource::Import(ImportSource::Module(n)) if &**n == "Basic")
        );
        assert_eq!(found[0].target, None);
        assert!(
            matches!(&found[1].source, LinkSource::Import(ImportSource::File(n)) if &**n == "b.jai")
        );
        assert_eq!(found[1].target.as_deref(), Some(Path::new("/p/b.jai")));
        assert!(matches!(&found[2].source, LinkSource::Load(p) if p == "x/../y.jai"));
        assert_eq!(found[2].target.as_deref(), Some(Path::new("/p/y.jai")));
        assert_eq!(&text[found[2].string.clone()], "\"x/../y.jai\"");
        assert!(text[found[2].directive.clone()].starts_with("#load"));
        assert_eq!(found[3].target.as_deref(), Some(Path::new("/p/d")));
        assert!(directive_links(Path::new("/p/a.jai"), "\"unterminated").is_empty());
    }

    #[test]
    fn closure_follows_loads_and_cycles() {
        let dir = fixture(
            "closure",
            &[
                ("main.jai", "#load \"a.jai\"; #load \"gone.jai\";"),
                ("a.jai", "#load \"sub/b.jai\";"),
                ("sub/b.jai", "#load \"../main.jai\";"),
                ("other.jai", ""),
            ],
        );
        let main = dir.join("main.jai");
        let closure = load_closure(&DiskFs, &main, 100);
        let names: Vec<_> = closure
            .iter()
            .map(|p| crate::paths::slashed(p.strip_prefix(&dir).unwrap()))
            .collect();

        assert_eq!(names, ["a.jai", "main.jai", "sub/b.jai"]);
        // A cycle loads the root back; without one, the root is not among what it reaches.
        assert!(reachable_loads(&DiskFs, &main, 100).contains(&main));
        let a = dir.join("a.jai");

        assert!(!reachable_loads(&DiskFs, &dir.join("other.jai"), 100).contains(&a));
        // The limit counts the root.
        assert_eq!(load_closure(&DiskFs, &main, 2).len(), 2);
    }

    #[test]
    fn a_shared_part_outside_its_module_folder_lints_as_that_module() {
        let dir = fixture(
            "loading-module",
            &[
                ("Tool/module.jai", "#load \"../internal/tool/part.jai\";"),
                ("Other/module.jai", ""),
                ("internal/tool/part.jai", "part :: () {}"),
                ("internal/tool/orphan.jai", ""),
            ],
        );
        let options = RootOptions::linter(vec![dir.clone()]);
        let mut cache = LoadCache::default();
        let root = |file: &str, cache: &mut LoadCache| {
            resolve_root(&DiskFs, &DiskFs.key(&dir.join(file)), &options, cache)
        };

        assert!(matches!(
            root("internal/tool/part.jai", &mut cache),
            Root::Module { name, .. } if name == "Tool"
        ));
        // Nothing loads it, so it stays a module of its own.
        assert!(matches!(
            root("internal/tool/orphan.jai", &mut cache),
            Root::Module { name, .. } if name == "internal/tool/orphan"
        ));
    }

    #[test]
    fn program_parameters_are_the_second_import_list() {
        assert!(sets_program_parameters("#import \"M\"()(A = true);"));
        assert!(sets_program_parameters(
            "X :: #import,file \"m.jai\"(f(1))(A = f(2));"
        ));
        assert!(!sets_program_parameters("#import \"M\"(A = true);"));
        assert!(!sets_program_parameters("#import \"M\"()();"));
        assert!(!sets_program_parameters("#import \"M\"; f :: () {}"));
    }

    #[test]
    fn linter_roots() {
        let dir = fixture(
            "linter",
            &[
                ("prog/main.jai", "#load \"a.jai\";"),
                ("prog/a.jai", "#load \"deep/b.jai\";"),
                ("prog/deep/b.jai", ""),
                ("prog/alone.jai", ""),
                ("mods/Thing/module.jai", "#load \"part.jai\";"),
                ("mods/Thing/part.jai", ""),
                ("mods/Flat.jai", ""),
            ],
        );
        let options = RootOptions::linter(vec![dir.join("mods")]);
        let mut cache = LoadCache::default();
        let mut root = |path: &str| resolve_root(&DiskFs, &dir.join(path), &options, &mut cache);

        assert_eq!(
            root("prog/deep/b.jai"),
            Root::Program(dir.join("prog/main.jai"))
        );
        assert_eq!(root("prog/a.jai"), Root::Program(dir.join("prog/main.jai")));
        assert_eq!(
            root("prog/alone.jai"),
            Root::Program(dir.join("prog/alone.jai"))
        );
        assert_eq!(
            root("mods/Thing/part.jai"),
            Root::Module {
                entry: dir.join("mods/Thing/module.jai"),
                name: "Thing".into(),
                dir: dir.join("mods"),
            }
        );
        assert!(matches!(root("mods/Flat.jai"), Root::Module { name, .. } if name == "Flat"));
    }

    /// Where the linter and the language server are meant to agree, they do; the tie-break is
    /// the option that makes them differ.
    #[test]
    fn linter_and_language_server_agree_on_the_same_tree() {
        let dir = fixture(
            "agree",
            &[
                ("main.jai", "#load \"a.jai\";"),
                ("a.jai", "#load \"deep/b.jai\";"),
                ("deep/b.jai", ""),
                ("lone.jai", ""),
                ("Thing/module.jai", "#load \"part.jai\";"),
                ("Thing/part.jai", ""),
            ],
        );
        let linter = RootOptions::linter(Vec::new());
        let server = RootOptions::language_server(Some(dir.clone()));

        for file in [
            "deep/b.jai",
            "a.jai",
            "main.jai",
            "lone.jai",
            "Thing/part.jai",
        ] {
            let file = dir.join(file);
            let by_linter = resolve_root(&DiskFs, &file, &linter, &mut LoadCache::default());
            let by_server = resolve_root(&DiskFs, &file, &server, &mut LoadCache::default());

            assert_eq!(by_linter.path(), by_server.path(), "{}", file.display());
        }
    }

    #[test]
    fn tie_breaks_differ_when_loaders_disagree() {
        // `sub/leaf.jai` is loaded by `sub/zeta.jai` and by `top.jai`, neither of which loads
        // the other. The linter's rule takes the nearest-first, first-by-path outermost loader;
        // the language server's takes the shallowest.
        let dir = fixture(
            "tie",
            &[
                ("top.jai", "#load \"sub/leaf.jai\";"),
                ("sub/zeta.jai", "#load \"leaf.jai\";"),
                ("sub/leaf.jai", ""),
            ],
        );
        let leaf = dir.join("sub/leaf.jai");
        let resolve = |options: &RootOptions| {
            resolve_root(&DiskFs, &leaf, options, &mut LoadCache::default())
        };
        let linter = RootOptions::linter(Vec::new());
        let server = RootOptions::language_server(Some(dir.clone()));

        assert_eq!(resolve(&linter), Root::Program(dir.join("sub/zeta.jai")));
        assert_eq!(resolve(&server), Root::Program(dir.join("top.jai")));
        // The tie-break is an option of its own, whichever search finds the loaders.
        let mut mixed = server.clone();

        mixed.tie_break = TieBreak::Outermost;
        assert_eq!(resolve(&mixed), Root::Program(dir.join("sub/zeta.jai")));
        let mut mixed = linter.clone();

        mixed.tie_break = TieBreak::ModuleFirstShallowest;
        assert_eq!(resolve(&mixed), Root::Program(dir.join("top.jai")));
    }
}

#[cfg(test)]
mod import_path_tests {
    use super::*;

    fn paths(list: &[&str]) -> Vec<PathBuf> {
        list.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn local_modules_then_configured_then_extra_then_stdlib() {
        let found = import_paths(
            Path::new("/p/app"),
            &paths(&["/p/vendor"]),
            &paths(&["/x", "/y"]),
            Path::new("/std"),
        );

        assert_eq!(
            found,
            paths(&["/p/app/modules", "/p/vendor", "/x", "/y", "/std"])
        );
    }

    #[test]
    fn a_repeated_folder_keeps_its_first_place_and_missing_ones_stay() {
        let found = import_paths(
            Path::new("/p"),
            &paths(&["/p/./modules", "/nowhere"]),
            &paths(&["/p/x/../vendor", "/p/vendor", "/std"]),
            Path::new("/std"),
        );

        assert_eq!(
            found,
            paths(&["/p/modules", "/nowhere", "/p/x/../vendor", "/std"])
        );
    }

    #[test]
    fn parents_are_not_searched() {
        let found = import_paths(Path::new("/p/a/b"), &[], &[], Path::new("/std"));

        assert_eq!(found, paths(&["/p/a/b/modules", "/std"]));
    }

    #[test]
    fn added_folders_land_where_extra_would() {
        let base = import_paths(Path::new("/p"), &[], &paths(&["/e"]), Path::new("/std"));
        let mut added = base.clone();

        add_import_dirs(&mut added, &paths(&["/p/modules", "/v", "/e", "/w"]));
        assert_eq!(
            added,
            import_paths(
                Path::new("/p"),
                &[],
                &paths(&["/e", "/v", "/w"]),
                Path::new("/std")
            )
        );
    }

    #[test]
    fn modules_are_found_through_the_import_folders() {
        let key = |p: &Path| p.to_path_buf();
        let dirs = paths(&["/m", "/std"]);
        let import =
            |root: &str, parameters| module_import(Path::new(root), &dirs, parameters, &key);

        assert_eq!(
            import("/std/Extensions/SIMD/module.jai", false),
            Some(("#import \"Extensions/SIMD\";".into(), PathBuf::from("/std")))
        );
        assert_eq!(
            import("/m/Tools.jai", false),
            Some(("#import \"Tools\";".into(), PathBuf::from("/m")))
        );
        assert_eq!(import("/elsewhere/x.jai", false), None);
        assert_eq!(
            import("/elsewhere/x.jai", true),
            Some((
                "#import,file \"/elsewhere/x.jai\";".into(),
                PathBuf::from("/elsewhere")
            ))
        );
    }

    #[test]
    fn a_module_program_searches_its_own_folder_after_the_configured_ones() {
        let inputs = ProgramInputs {
            configured: paths(&["/p/vendor"]),
            extra: paths(&["/e"]),
            packages: Vec::new(),
            stdlib: "/std".into(),
        };
        let module = Root::Module {
            entry: "/lib/Tools/module.jai".into(),
            name: "Tools".into(),
            dir: "/lib".into(),
        };

        assert_eq!(
            program_for(module, &inputs).import_dirs,
            paths(&["/lib/modules", "/p/vendor", "/lib", "/e", "/std"])
        );
        let program = program_for(Root::Program("/p/main.jai".into()), &inputs);

        assert_eq!(
            program.import_dirs,
            paths(&["/p/modules", "/p/vendor", "/e", "/std"])
        );
    }
}
