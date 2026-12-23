//! Project structure shared by the tools that read a Jai project without compiling all of it:
//! where a project's base folder is, which `#load`/`#import` directives a file writes, which files a program's `#load`s
//! reach, and which root file a source file is compiled from.
//!
//! The language server and the linter both build on this; neither walks
//! `#load`s itself.
//!
//! - [`project_base`]: the folder a project is based in (settings are in the `jacket-config` crate).
//! - [`scan_directives`] / [`directive_links`]: `#load` and `#import` found from tokens.
//! - [`import_paths`]: the one module search order; [`resolve_program`] adds the root a file
//!   is compiled from, [`module_import`] how a program imports a module file.
//! - [`ProjectFs`]: the files a walk sees (the disk, or an editor's open buffers over it).
//! - [`load_closure`]: every file a root reaches through `#load`.
//! - [`resolve_root`]: the file a source file belongs to, with [`RootOptions`] choosing the
//!   rules (the linter's and the language server's differ on purpose).
//!
//! The one place that knows how a Jai project is laid out for tools that don't compile all of it: the base folder, the entry files, the `#load`/`#import` directives of a file, which files a program's loads reach, and the module search order. `jaic`, `jailint` and `jailsp` all use it.
//!
//! `jacket.toml` itself is read by `crates/jacket-config` (jacket).
//!
//! ## Base, entries and import paths
//!
//! - **Base and entries.** `project_base` is the folder of the nearest config, else the innermost workspace folder holding the file. Entries are `[project] entry`, else whichever of `build.jai`, `first.jai`, `main.jai`, `src/main.jai`, `module.jai` exist.
//! - **Import paths.** `import_paths(main_dir, configured, extra, stdlib)` decides the module search order for every tool. Tools set up a compile the same way: `ProgramInputs::for_file` finds the enclosing standard library (a checkout's `stdlib/` wins), then `sema::Options::for_program` builds the paths.
//! - **Directives.** `scan_directives(tokens)` finds `#load` and `#import` from lexer tokens, so it works while the text does not parse.
//! - **Files.** `ProjectFs` is what a walk sees: `DiskFs`, or the editor's open buffers over the disk. Metaprogram-added files are recorded as `edges`, which `load_closure` follows.
//! - **Roots.** `resolve_root` returns a module (the `module.jai` whose loads reach the file, or the entry of an import folder) or a program (the file that loads it, else the file itself). `RootOptions` differs per tool:
//!   - `linter(import_dirs)`: module detection on, loaders looked for in the file's folder and two above, outermost loader wins.
//!   - `language_server(folder)`: no module detection, loaders anywhere under `folder`, `module.jai` first then shallowest.
//!
//! The tools agree whenever one loader chain exists and differ only when several unrelated files load one file; that is the tie-break option, not a divergence.
//!
//! ## Module search order
//!
//! `#import "Name"` finds `Name.jai`, else `Name/module.jai`, in these roots, first match wins (`sema::modules::search_roots`):
//!
//! | # | Root | Set by |
//! | --- | --- | --- |
//! | 0 | the bootstrap entry, only for the name `Preload` | `Options::preload` |
//! | 1 | `modules/` next to the importing file | the file's folder |
//! | 2 | the importing file's package folders, if it is inside a dependency | `-package_import_dir`, from the dependency's `[package] import_path` |
//! | 3 | `<main_dir>/modules` | `import_paths` |
//! | 4 | `[project] import_path` folders, and the folders holding `[dependencies]` | `jacket.toml` (passed as `-import_dir`) |
//! | 5 | `-import_dir` / `-I` folders and tool additions | the command line |
//! | 6 | the standard library | `set_stdlib` |
//!
//! Root 2 is only searched by files below a dependency's folder, and the innermost dependency counts. `-package_import_dir <package>=<folder>` adds a folder for the files under `<package>`; `jacket` passes one for each folder in a dependency's `[package] import_path` (else its `[project] import_path`; see dependencies). A dependency can therefore find the modules it vendors, but it cannot replace `Basic` or any other module for the program or for another dependency. Paths are compared as spelled, so the package folder must be spelled the way the compiler reaches the dependency's files (under `<main_dir>/modules`, or the folder `jacket.toml` gives).
//!
//! When no root has the name as written, the first root with exactly one module whose name differs only in case supplies it, so `#import "Posix"` finds `POSIX` as it does on a case-insensitive file system (macOS, Windows). An exact match in any root wins first, and two modules in one folder that differ only in case match nothing.
//!
//! If no root has `Preload`, the prelude is looked up in the same roots (`JAIC_PRELUDE` overrides). There are no special cases: no `Basic` rule, and a file's own location doesn't count.
//!
//! So a project folder holding a module named like a library one (`Windows`, `Thread`) replaces it for the whole program, library modules included. For that reason `stdlib/internal` reaches platform bindings through private modules (`internal/bindings/windows-api`, the parts of `internal/bindings/posix`, ...). `X11` is the exception: its globals are public API, so the window code shares the program's module.
//!
//! ## Changing project rules
//!
//! - Add a setting in `crates/jacket-config/src/schema.rs`.
//! - Change root rules by adding a variant to `TieBreak` or `LoaderSearch`, and extend `linter_and_language_server_agree_on_the_same_tree` and `tie_breaks_differ_when_loaders_disagree`.
//! - Change the search order in `search_roots`, extend `search_roots_in_order` and `a_packages_folders_reach_only_its_own_files` (`sema/modules/filesystem.rs`), and `import_paths` for roots outside the compiler. Fixtures: `crates/jaic-cli/tests/module_r*`.
//! - A file system that keeps the loader graph between calls (the language server's `IndexFs`) overrides `ProjectFs::loader_graph`.
//!
//! ## Related code
//!
//! `jaic::lexer`, `jaic::paths`, `jaic::ast::ImportSource`, `jacket-config`.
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

/// The folder an installation keeps the libraries it ships built for `target` in: `bindings/`
/// beside `stdlib/`, in a folder of the platform's name. It holds builds for desktop systems
/// with their usual C compilers; for any other target there is no such folder.
///
/// ```
/// use std::path::Path;
///
/// use jaic::target::Target;
///
/// let target = Target::parse("x86_64-unknown-linux-gnu").unwrap();
/// let dir = jaic::project::shipped_bindings_dir(Path::new("/jacket/stdlib"), target);
///
/// assert_eq!(dir.unwrap(), Path::new("/jacket/bindings/linux-x64"));
/// ```
pub fn shipped_bindings_dir(stdlib: &Path, target: crate::target::Target) -> Option<PathBuf> {
    let platform = target.bindings_platform()?;

    Some(stdlib.parent()?.join("bindings").join(platform))
}

/// The folder an installation keeps the declarations of the libraries' default versions in, for every target:
/// `bindings/any/` beside `stdlib/`. An import finds them when there is no build of the library, which
/// [`shipped_bindings_dir`] or the project holds.
///
/// ```
/// use std::path::Path;
///
/// let dir = jaic::project::default_bindings_dir(Path::new("/jacket/stdlib"));
///
/// assert_eq!(dir.unwrap(), Path::new("/jacket/bindings/any"));
/// ```
pub fn default_bindings_dir(stdlib: &Path) -> Option<PathBuf> {
    Some(stdlib.parent()?.join("bindings").join("any"))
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
    /// The builds of the project's libraries, per target.
    pub bindings: jacket_config::bindings::Roots,
    pub stdlib: PathBuf,
}

impl ProgramInputs {
    /// The inputs of the program whose main file is `main`. A file inside a standard library
    /// (a folder with a prelude) is analysed against that library; any other file against
    /// `default_stdlib`. Folders beyond those are set on the result. Every tool decides the library here, so they agree on which one a file
    /// is compiled with.
    pub fn for_file(fs: &dyn crate::sema::FileSystem, main: &Path, default_stdlib: &Path) -> Self {
        let stdlib = crate::enclosing_stdlib(fs, main, default_stdlib)
            .unwrap_or_else(|| default_stdlib.to_path_buf());
        let canonical =
            |path: &Path| crate::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());

        Self {
            configured: Vec::new(),
            // A library inside the standard library is found through it already; its folder ahead
            // of the standard library would let a sibling hide a base module (in the tests of
            // `stdlib/Extensions/Postgres`, `#import "File"` would find `Extensions/File`).
            extra: crate::paths::library_import_dir(main)
                .filter(|dir| !canonical(dir).starts_with(canonical(&stdlib)))
                .into_iter()
                .collect(),
            packages: Vec::new(),
            bindings: jacket_config::bindings::Roots::default(),
            stdlib,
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
    /// The builds of the project's libraries, per target.
    pub bindings: jacket_config::bindings::Roots,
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
            Root::Program(p) => p.parent().map_or_default(Path::to_path_buf),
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
        bindings: inputs.bindings.clone(),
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
        // Written into a string: a Windows path's backslashes are not escapes.
        let path = root.to_str()?.replace('\\', "\\\\").replace('"', "\\\"");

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
pub fn scan_directives(tokens: &[Token], literals: &crate::lexer::Literals) -> Vec<DirectiveLink> {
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

        // `#load("x")`: the string may be in parentheses.
        if matches!(tokens.get(at).map(|t| &t.tok), Some(Tok::Punct(P::LParen)))
            && matches!(
                tokens.get(at + 2).map(|t| &t.tok),
                Some(Tok::Punct(P::RParen))
            )
        {
            at += 1;
        }

        let Some(Token {
            tok: Tok::Str(bytes),
            span,
            ..
        }) = tokens.get(at)
        else {
            continue;
        };
        let path = String::from_utf8_lossy(literals.str(*bytes)).into_owned();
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
    let mut links = scan_directives(&tokens, tokens.literals());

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
    reachable_from_any(fs, std::iter::once(root), limit)
}

/// Files reachable from any of `roots` through [`ProjectFs::edges`]: what [`reachable_loads`]
/// gives for each root, joined. A root is in the answer only when another root or a cycle
/// loads it. Every file's `#load`s are read once however many roots reach it, so a tree of
/// thousands of files that load shared files costs one walk, not one per file.
///
/// ```ignore
/// let loaded = reachable_from_any(&DiskFs, files.iter().map(PathBuf::as_path), usize::MAX);
/// ```
pub fn reachable_from_any<'a>(
    fs: &dyn ProjectFs,
    roots: impl IntoIterator<Item = &'a Path>,
    limit: usize,
) -> BTreeSet<PathBuf> {
    let mut seen = BTreeSet::new();
    let mut pending: Vec<PathBuf> = roots.into_iter().map(|r| fs.key(r)).collect();
    let mut expanded = BTreeSet::new();

    while let Some(file) = pending.pop() {
        if !expanded.insert(file.clone()) {
            continue;
        }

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
    /// The sorted keys of the `.jai` files of a folder, so a folder's files are resolved once
    /// however many of them look for their loader.
    folders: BTreeMap<PathBuf, Vec<PathBuf>>,
}

impl LoadCache {
    fn jai_files_in(&mut self, fs: &dyn ProjectFs, dir: &Path) -> &[PathBuf] {
        self.folders.entry(dir.to_path_buf()).or_insert_with(|| {
            let mut files: Vec<PathBuf> = fs
                .list_dir(dir)
                .into_iter()
                .map(|(name, _)| dir.join(name))
                .filter(|p| p.extension().is_some_and(|e| e == "jai") && fs.is_file(p))
                .map(|p| fs.key(&p))
                .collect();

            files.sort();
            files
        })
    }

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
    // A test `jacket test` builds as a program of its own is one wherever it lives, also below
    // an import folder: its imports search the `modules` folder beside it.
    let test_program = crate::test_notes::test_program_root(file, |p| {
        fs.read(p)
            .is_some_and(|text| crate::test_expectations::Expectations::is_present(&text))
    })
    .is_some();

    if let Some(import_dirs) = options.import_dirs.as_ref().filter(|_| !test_program)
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

    if test_program {
        return Root::Program(file.to_path_buf());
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

    scan_directives(&tokens, tokens.literals())
        .iter()
        .any(|link| {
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
        let candidates: Vec<PathBuf> = cache
            .jai_files_in(fs, dir)
            .iter()
            .filter(|p| *p != file)
            .cloned()
            .collect();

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
mod tests;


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
            bindings: jacket_config::bindings::Roots::default(),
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
