//! Path helpers shared by the compiler, the language server and the linter: lexical
//! normalisation, canonicalisation without Windows' verbatim prefix, a cache for it, and the
//! standard library directory a native tool starts with.
//!
//! Which file a path names is decided by one key, `FileSystem::canonical` (`crates/jaic-syntax/src/filesystem.rs`), never by spelling. `./src/main.jai`, `src//main.jai`, `src/../src/main.jai`, a symlinked path, and a differently cased spelling on a case-insensitive disk are one file.
//!
//! ## Canonical paths
//!
//! - `canonical` normalises lexically, then resolves on disk when the file exists (symlinks, on-disk case, no `\\?\` prefix). Files not on disk (unsaved buffers, the browser file system) keep their lexical form.
//! - `SourceState::canon` remembers answers and, for a regular file, takes the real path of its folder plus the file's name from `FileSystem::plain_files` (one listing per folder), so a folder is walked once. A name not in the listing (another case, a link) is resolved by walking the path.
//! - The language server's `OverlayFs` also folds Windows drive letters and separators, so open documents meet disk files in the same key.
//! - The key deduplicates loaded files, maps open documents to compiled files, and decides which files record editor facts: everything under the root file's folder plus all open documents. A build file adding `../src/main.jai` still gives that file hover and diagnostics.
//! - Display keeps the user's spelling (diagnostics, `#filepath`).
//!
//! ## Changing path handling
//!
//! Path helpers live in this file, shared by `jaic`, `jailsp` and `jailint`: `file_identity`, `normalize`, `canonicalize`, `CanonCache`, `default_stdlib_dir()`. Add new ones there.
//!
//! Compare paths through `canonical`, never `==` or `starts_with` on strings, and fix `canonical` rather than patching a comparison site. Virtual sources (`<input>`) compare as written.
//!
//! Tests: `crates/jai-language-server/tests/build_file_entries.rs`.
//!
//! The prelude supplies the built-in types, `Context` and allocators loaded before a program. Its module name is always `prelude`; `#import "Preload"` aliases it whatever the file is called.
//!
//! ```sh
//! JAIC_STDLIB=/path/to/stdlib JAIC_PRELUDE=Base.jai jaic hello.jai
//! ```
//! ## Finding the prelude
//!
//! - The stdlib folder comes from `JAIC_STDLIB`, then `stdlib/` beside the executable (following symlinks), then, in a build made from a checkout, that checkout's `stdlib/`. The checkout's folder is `source_stdlib` in this file, taken from where the crate was compiled, so the target folder and the working directory do not matter. Release packaging sets `JACKET_PACKAGED_BUILD` (`tools/dev/build_pgo.py`), which leaves it out: a packaged binary never names a path of the machine that built it. Without any of them `jaic`, `jailint` and `jailsp` stop with the missing-stdlib error, which for a source build names the checkout's folder.
//! - `jaic::PRELUDE_ENTRIES` (`crates/jaic-syntax/src/lib.rs`) lists candidates relative to that folder in priority order: `prelude/module.jai`, then `Preload.jai`. Detection uses the compiler's `FileSystem`, so browser files follow the same rules.
//! - `JAIC_PRELUDE` overrides detection. Absolute paths may be outside the stdlib; relative ones resolve from it; empty means detect. A missing explicit file is an error, never a fallback.
//! - The stdlib folder stays the module root wherever the prelude file lives. Relative `#load` paths still resolve from the file containing the directive.
//!
//! ## Changing the candidates
//!
//! - Add a relative path to `PRELUDE_ENTRIES` with a detection-order and root-recovery test.
//! - Front ends call `Options::set_stdlib`, which sets both `preload` and `preload_stdlib`; keep them together. `stdlib_root_from_preload` is only for detected layouts and older callers.
//! - The selected file is excluded from import suggestions and language-server auto-import by path.
//!
//! Editors: VS Code `jacket.stdlib.prelude` and Neovim `stdlib = { prelude = 'Base.jai' }` pass `JAIC_PRELUDE` to `jailsp` and `jaic`. The browser has no environment and detects on its virtual filesystem.
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

use crate::fxhash::HashMap;

/// The file a folder module is entered through: `Name/module.jai`.
pub const MODULE_ENTRY: &str = "module.jai";

/// Whether `path` is the entry file of a folder module.
pub fn is_module_entry(path: &Path) -> bool {
    path.file_name().is_some_and(|name| name == MODULE_ENTRY)
}

/// The entry file of the folder module `dir`.
pub fn module_entry(dir: &Path) -> PathBuf {
    dir.join(MODULE_ENTRY)
}

/// The single-file form of the module at `module`: `module` with `.jai` appended, so a module
/// named `Vec.2` is `Vec.2.jai` (`with_extension` would make it `Vec.jai`).
pub fn module_file(module: &Path) -> PathBuf {
    let mut name = module.as_os_str().to_os_string();

    name.push(".jai");
    PathBuf::from(name)
}

/// `dir` and the `relative` path below it, moved down into the last `modules` folder on that
/// path, if there is one: `(dir/a/modules, X/module.jai)` for `a/modules/X/module.jai`.
pub fn innermost_modules_folder(dir: &Path, relative: &Path) -> (PathBuf, PathBuf) {
    let parts: Vec<_> = relative.components().collect();
    let Some(at) = parts
        .iter()
        .take(parts.len().saturating_sub(1))
        .rposition(|c| c.as_os_str() == "modules")
    else {
        return (dir.to_path_buf(), relative.to_path_buf());
    };

    (
        dir.join(parts[..=at].iter().collect::<PathBuf>()),
        parts[at + 1..].iter().collect(),
    )
}

pub use jacket_config::{slashed, to_slash};

/// The name a module is known by: its path below an import directory, `/`-separated
/// (`Extensions/SIMD`).
pub fn module_key(relative: &Path) -> String {
    slashed(relative)
}

/// A path as the program sees it (`#file`, `#filepath`): `/`-separated on Windows too, so a
/// metaprogram can put it in a string literal or splice it into `#load "..."` without escaping
/// backslashes.
pub fn program_path(path: &str) -> String {
    if cfg!(windows) {
        to_slash(path)
    } else {
        path.to_string()
    }
}

/// Lexically normalize `a/./b/../c` without touching the filesystem.
pub fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();

    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                // `/..` is `/`, as on a real filesystem; a relative path keeps leading `..`.
                if out.has_root() && out.parent().is_none() {
                } else if out
                    .components()
                    .next_back()
                    .is_none_or(|c| c == Component::ParentDir)
                    || !out.pop()
                {
                    out.push("..");
                }
            }
            c => out.push(c.as_os_str()),
        }
    }

    out
}

/// `std::fs::canonicalize` without Windows' verbatim prefix: `\\?\C:\dir` becomes `C:\dir` and
/// `\\?\UNC\server\share` becomes `\\server\share`. A verbatim working directory or `#file` breaks
/// programs: `/tmp` relative to `\\?\C:\dir` is no folder on drive C, and the prefix shows up in
/// every path the program prints. Elsewhere this is `std::fs::canonicalize`.
pub fn canonicalize(path: impl AsRef<Path>) -> io::Result<PathBuf> {
    let real = std::fs::canonicalize(path)?;
    Ok(strip_verbatim(&real.to_string_lossy()).map_or(real, Into::into))
}

/// [`canonicalize`], or the absolute spelling of a path that is there and is not a link when its
/// real path cannot be asked for, as inside a Windows `AppContainer`. A link keeps the error:
/// without its target it has no identity, and a walk could loop through it.
///
/// ```
/// let manifest = jaic_syntax::paths::canonicalize_or_absolute("Cargo.toml")?;
/// assert!(manifest.is_absolute());
/// # Ok::<(), std::io::Error>(())
/// ```
pub fn canonicalize_or_absolute(path: impl AsRef<Path>) -> io::Result<PathBuf> {
    let path = path.as_ref();

    absolute_unless_link(path, canonicalize(path))
}

fn absolute_unless_link(path: &Path, resolved: io::Result<PathBuf>) -> io::Result<PathBuf> {
    resolved.or_else(|error| {
        if path.is_symlink() || !path.exists() {
            return Err(error);
        }

        std::path::absolute(path).map(|full| normalize(&full))
    })
}

/// `resolved`, or the absolute spelling of a `path` that is there but could not be resolved
/// (Windows cannot name a file's real path inside an `AppContainer`). A program's `#filepath` is
/// taken from this, so it must not stay relative. `None` when there is nothing at `path`.
pub fn real_or_absolute(path: &Path, resolved: io::Result<PathBuf>) -> Option<PathBuf> {
    if let Ok(real) = resolved {
        return Some(real);
    }

    if !path.exists() {
        return None;
    }

    std::path::absolute(path).ok().map(|full| normalize(&full))
}

/// The plain form of a verbatim Windows path (see [`canonicalize`]), or `None` when `path` is not
/// verbatim or has no plain form (a component that Win32 path parsing would change).
pub fn strip_verbatim(path: &str) -> Option<String> {
    let rest = path.strip_prefix(r"\\?\")?;
    let plain = if let Some(share) = rest.strip_prefix(r"UNC\") {
        format!(r"\\{share}")
    } else {
        let drive = rest.as_bytes();

        if drive.len() < 2 || !drive[0].is_ascii_alphabetic() || drive[1] != b':' {
            return None;
        }

        rest.to_string()
    };
    // Win32 parsing trims trailing dots and spaces and treats `/` as a separator; such names only
    // mean the same thing in their verbatim form, as does anything longer than MAX_PATH.
    let odd = plain.contains('/')
        || plain.len() >= 260
        || plain
            .split('\\')
            .any(|c| c.ends_with('.') || c.ends_with(' '));

    (!odd).then_some(plain)
}

/// A native path in the one spelling tools compare: on Windows without the verbatim prefix,
/// `/`-separated, with an upper-case drive letter; elsewhere as it is. `None` for a verbatim path
/// that has no plain form.
pub fn native_spelling(path: &str, windows: bool) -> Option<String> {
    if !windows {
        return Some(path.to_owned());
    }

    let mut result = path.to_owned();

    if result.starts_with(r"\\?\") {
        result = strip_verbatim(&result)?;
    }

    result = to_slash(&result);
    let bytes = result.as_bytes();

    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        result.replace_range(0..1, &result[..1].to_ascii_uppercase());
    }

    Some(result)
}

/// The identity of the file at `path` on `fs`: its canonical path (links resolved when the file
/// system can; a path that is not there yet resolves through its nearest folder that is) in [`native_spelling`] form. File names keep their case, since canonicalization
/// already knows the real spelling and some Windows folders are case-sensitive. The language
/// server, the linter and the compiler's own file table all compare files through this, so one
/// file reached through a link, a verbatim prefix or a different drive-letter case is one file.
pub fn file_identity(fs: &dyn crate::filesystem::FileSystem, path: &Path) -> PathBuf {
    file_identity_on(fs, path, cfg!(windows))
}

/// [`file_identity`] with the Windows rules chosen by `windows` (for tests on any host).
pub fn file_identity_on(
    fs: &dyn crate::filesystem::FileSystem,
    path: &Path,
    windows: bool,
) -> PathBuf {
    let canonical = fs.canonical(path);

    if canonical != normalize(path) || fs.is_file(path) || fs.is_dir(path) {
        return identity_spelling_on(&canonical, windows);
    }

    // A path that is not there yet (a file the editor opened before it was saved) is where it
    // will be: under its nearest folder that exists, which is what the file will resolve to.
    for parent in path.ancestors().skip(1) {
        if fs.is_dir(parent) {
            let suffix = path.strip_prefix(parent).expect("an ancestor is a prefix");

            return identity_spelling_on(
                &file_identity_on(fs, parent, windows).join(suffix),
                windows,
            );
        }
    }

    identity_spelling_on(&canonical, windows)
}

/// [`native_spelling`] of an already canonical path, left as it is when it has no plain form.
pub fn identity_spelling(path: &Path) -> PathBuf {
    identity_spelling_on(path, cfg!(windows))
}

fn identity_spelling_on(path: &Path, windows: bool) -> PathBuf {
    path.to_str()
        .and_then(|text| native_spelling(text, windows))
        .map_or_else(|| path.to_path_buf(), PathBuf::from)
}

/// Answers about paths, remembered: the file system does not change under one run, and a
/// program names hundreds of the same files. Holds at most [`CanonCache::LIMIT`] paths and starts
/// over beyond that.
#[derive(Default)]
pub struct CanonCache(Mutex<HashMap<PathBuf, PathBuf>>);

impl CanonCache {
    /// How many paths are kept before the cache is emptied.
    pub const LIMIT: usize = 20_000;

    /// An empty cache.
    pub fn new() -> Self {
        Self::default()
    }

    /// [`canonicalize`] of `path`, remembered. Only paths that exist are kept: a missing file
    /// may appear later.
    pub fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        if let Some(found) = self.lookup(path) {
            return Ok(found);
        }

        let real = canonicalize(path)?;

        self.store(path, real.clone());
        Ok(real)
    }

    /// The remembered answer for `path`, else what `resolve` gives (which is then remembered).
    pub fn get_or_insert_with(
        &self,
        path: &Path,
        resolve: impl FnOnce(&Path) -> PathBuf,
    ) -> PathBuf {
        if let Some(found) = self.lookup(path) {
            return found;
        }

        let found = resolve(path);

        self.store(path, found.clone());
        found
    }

    /// [`file_identity`] of `path` in `fs`, remembered, a path that is not there yet included
    /// (a module search tests many that are not): [`CanonCache::clear`] when files appear.
    pub fn identity(&self, fs: &dyn crate::filesystem::FileSystem, path: &Path) -> PathBuf {
        self.get_or_insert_with(path, |path| file_identity(fs, path))
    }

    /// Forget everything (files appeared or went away).
    pub fn clear(&self) {
        self.0.lock().expect("path cache lock").clear();
    }

    /// The remembered answer for `path`, if there is one.
    pub fn get(&self, path: &Path) -> Option<PathBuf> {
        self.lookup(path)
    }

    /// Remember that `path` is `found`.
    pub fn remember(&self, path: &Path, found: PathBuf) {
        self.store(path, found);
    }

    fn lookup(&self, path: &Path) -> Option<PathBuf> {
        self.0.lock().expect("path cache lock").get(path).cloned()
    }

    fn store(&self, path: &Path, found: PathBuf) {
        let mut map = self.0.lock().expect("path cache lock");

        if map.len() >= Self::LIMIT {
            map.clear();
        }

        // The cache outlives the compile asking: the entry and the table's growth are made
        // apart from the compile's own blocks (see `placement`).
        crate::placement::long_lived(|| {
            map.insert(path.to_path_buf(), found.clone());
        });
    }
}

/// The standard library directory for a native `jaic`, `jailsp`, `jailint` or `jacket`, first
/// match wins:
///
/// 1. `JAIC_STDLIB`.
/// 2. `stdlib/` next to the executable (release archives). This is checked both where the
///    executable was started from and, through symlinks, where it really is: an archive unpacked
///    into `/opt` and linked from `~/bin` finds `/opt/.../stdlib` (macOS reports the symlink's
///    path as the executable).
/// 3. The `stdlib/` of the source tree the binary was built from, see [`source_stdlib`]. Only
///    builds made from a checkout have one, so `cargo build` output runs from any target folder
///    and any working directory.
///
/// When none has a library, the answer is the source tree's folder for a source build and the
/// folder next to the executable otherwise, which [`crate::missing_stdlib`] then reports.
///
/// ```
/// let dir = jaic_syntax::default_stdlib_dir();
/// assert!(dir.ends_with("stdlib"));
/// ```
pub fn default_stdlib_dir() -> PathBuf {
    if let Some(dir) = jacket_config::env::STDLIB.os() {
        return dir.into();
    }

    let beside = beside_executable();

    if beside.is_empty() {
        return source_stdlib().unwrap_or_else(|| PathBuf::from("stdlib"));
    }

    choose_stdlib(&beside, source_stdlib(), &|dir| {
        dir.is_dir() && crate::find_preload(&crate::filesystem::NativeFs, dir).is_some()
    })
}

/// Where the standard library of this binary comes from, for a status line that names an unusual
/// one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StdlibSource {
    /// `JAIC_STDLIB` names a folder other than the checkout's.
    Variable,
    /// The folder beside the executable: an installed release.
    Executable,
    /// The `stdlib/` of the source tree the binary was built from, found by itself or named
    /// by `JAIC_STDLIB`.
    Checkout,
}

/// Where [`default_stdlib_dir`] finds the library.
///
/// ```
/// // A binary that finds its library has one of the three sources.
/// let _ = jaic_syntax::paths::stdlib_source();
/// ```
pub fn stdlib_source() -> StdlibSource {
    let same = |a: &Path, b: &Path| {
        a == b
            || matches!((std::fs::canonicalize(a), std::fs::canonicalize(b)), (Ok(a), Ok(b)) if a == b)
    };
    let variable = jacket_config::env::STDLIB.os().map(PathBuf::from);

    classify_stdlib(
        variable.as_deref(),
        &default_stdlib_dir(),
        (&beside_executable(), source_stdlib().as_deref()),
        &same,
    )
}

/// The `stdlib/` folders beside the executable, as it was started and where it really is.
fn beside_executable() -> Vec<PathBuf> {
    let Ok(exe) = std::env::current_exe() else {
        return Vec::new();
    };
    let real = std::fs::canonicalize(&exe).ok();

    [Some(exe), real]
        .into_iter()
        .flatten()
        .filter_map(|exe| exe.parent().map(|dir| dir.join("stdlib")))
        .collect()
}

/// [`stdlib_source`] for a library `chosen` (the variable's folder when there is one), the
/// folders `beside` the executable and the source tree's `source`, and how two folders are told
/// to be the same.
fn classify_stdlib(
    variable: Option<&Path>,
    chosen: &Path,
    (beside, source): (&[PathBuf], Option<&Path>),
    same: &dyn Fn(&Path, &Path) -> bool,
) -> StdlibSource {
    // A folder beside the executable is the installed one even when it is a link to a checkout's.
    if beside.iter().any(|dir| dir == chosen) {
        StdlibSource::Executable
    } else if source.is_some_and(|source| same(chosen, source)) {
        StdlibSource::Checkout
    } else if variable.is_some() {
        StdlibSource::Variable
    } else {
        StdlibSource::Executable
    }
}

/// The folder a binary reads when `JAIC_STDLIB` is unset: the first of `beside` that is
/// `usable`, then `source`, else `source` itself (so the error names the source tree) or the
/// first of `beside`.
fn choose_stdlib(
    beside: &[PathBuf],
    source: Option<PathBuf>,
    usable: &dyn Fn(&Path) -> bool,
) -> PathBuf {
    beside
        .iter()
        .chain(source.as_ref())
        .find(|dir| usable(dir))
        .cloned()
        .or(source)
        .or_else(|| beside.first().cloned())
        .unwrap_or_else(|| PathBuf::from("stdlib"))
}

/// The `stdlib/` folder of the source tree this binary was built from, which is where a build
/// made from a checkout finds its library without `JAIC_STDLIB`. A packaged release is built
/// with `JACKET_PACKAGED_BUILD` set (`tools/dev/build_pgo.py`) and has none: its library is the
/// folder in its archive, never a path from the machine that built it.
///
/// ```
/// // A build of this repository from a checkout knows its library.
/// if let Some(dir) = jaic_syntax::paths::source_stdlib() {
///     assert!(dir.ends_with("stdlib"));
/// }
/// ```
pub fn source_stdlib() -> Option<PathBuf> {
    let packaged = option_env!("JACKET_PACKAGED_BUILD").is_some_and(|flag| !flag.is_empty());

    source_stdlib_in(packaged, Path::new(env!("CARGO_MANIFEST_DIR")))
}

/// [`source_stdlib`] for the crate folder `manifest` (`<repo>/crates/<name>`).
fn source_stdlib_in(packaged: bool, manifest: &Path) -> Option<PathBuf> {
    if packaged {
        return None;
    }

    manifest.ancestors().nth(2).map(|root| root.join("stdlib"))
}

/// Whether the last component of `path` starts with a dot.
pub fn is_hidden(path: &Path) -> bool {
    path.file_name()
        .is_none_or(|n| n.as_encoded_bytes().starts_with(b"."))
}

/// The visible `.jai` files directly inside `dir`, sorted. An unreadable directory has none.
pub fn jai_files_in(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|p| p.extension().is_some_and(|e| e == "jai") && !is_hidden(p) && p.is_file())
        .collect();

    files.sort();
    files
}

/// The visible `.jai` files under `dir` at any depth, in path order. A directory or file
/// for which `prune` answers true is skipped, together with everything beneath it.
pub fn jai_files_under(dir: &Path, prune: &mut dyn FnMut(&Path) -> bool) -> Vec<PathBuf> {
    let mut out = Vec::new();

    collect_jai_files(dir, prune, &mut out);
    out
}

/// The visible `.jai` files under `dir` that git lists: tracked, or untracked and not ignored by
/// a `.gitignore`, `.git/info/exclude` or the user's global ignore file. A directory git
/// ignores is never read. Paths come in order, with `prune` applied to each directory and file
/// as [`jai_files_under`] does.
///
/// `Ok(None)` when `dir` is in no git work tree, which leaves the caller to walk the folder.
/// `Err` when it is in one but git cannot list it (not installed, say): the files would
/// otherwise include what the repository ignores.
///
/// ```
/// use jaic_syntax::paths::jai_files_in_git;
///
/// // A folder outside any git work tree is walked instead.
/// let dir = std::env::temp_dir().join("jaic-doc-not-a-repository");
/// std::fs::create_dir_all(&dir).unwrap();
/// if !dir.ancestors().any(|d| d.join(".git").exists()) {
///     assert_eq!(jai_files_in_git(&dir, &mut |_| false), Ok(None));
/// }
/// ```
pub fn jai_files_in_git(
    dir: &Path,
    prune: &mut dyn FnMut(&Path) -> bool,
) -> Result<Option<Vec<PathBuf>>, String> {
    if !dir.ancestors().any(|d| d.join(".git").exists()) {
        return Ok(None);
    }

    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
            "--",
            ".",
        ])
        .output()
        .map_err(|e| {
            format!(
                "`git` is needed to list the files of a git work tree, but it cannot be run ({e})\nhelp: install git, or pass the files by name"
            )
        })?;

    if !output.status.success() {
        let said = String::from_utf8_lossy(&output.stderr);

        if said.contains("not a git repository") {
            return Ok(None);
        }

        return Err(format!(
            "git could not list the files under `{}`: {}",
            dir.display(),
            said.trim()
        ));
    }

    let mut kept: HashMap<PathBuf, bool> = HashMap::default();
    let mut files: Vec<PathBuf> = Vec::new();

    for listed in output.stdout.split(|b| *b == 0).filter(|l| !l.is_empty()) {
        // As the walk outside git does, names that are not UTF-8 are listed too.
        #[cfg(unix)]
        let relative =
            Path::new(<std::ffi::OsStr as std::os::unix::ffi::OsStrExt>::from_bytes(listed));
        // git prints UTF-8 elsewhere.
        #[cfg(not(unix))]
        let Ok(relative) = std::str::from_utf8(listed).map(Path::new) else {
            continue;
        };

        if relative.extension().is_none_or(|e| e != "jai") {
            continue;
        }

        // Every folder on the way and the file itself must be visible and not pruned.
        let mut at = dir.to_path_buf();
        let mut visible = true;

        for part in relative.components() {
            at.push(part);

            let ok = *kept
                .entry(at.clone())
                .or_insert_with(|| !is_hidden(&at) && !prune(&at));

            if !ok {
                visible = false;
                break;
            }
        }

        if visible && at.is_file() {
            files.push(at);
        }
    }

    files.sort();
    files.dedup();
    Ok(Some(files))
}

fn collect_jai_files(dir: &Path, prune: &mut dyn FnMut(&Path) -> bool, out: &mut Vec<PathBuf>) {
    let mut children: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .collect();

    children.sort();

    for child in children {
        if is_hidden(&child) || prune(&child) {
            continue;
        }

        if child.is_dir() {
            collect_jai_files(&child, prune, out);
        } else if child.extension().is_some_and(|e| e == "jai") {
            out.push(child);
        }
    }
}

/// The folder a library's tests import it from: the parent of a library (a folder with a
/// `module.jai`) whose `tests` folder holds `file`, as `jacket test` passes it.
pub fn library_import_dir(file: &Path) -> Option<PathBuf> {
    let tests = file
        .ancestors()
        .skip(1)
        .find(|d| d.file_name().is_some_and(|n| n == "tests"))?;
    let library = tests.parent()?;

    library
        .join("module.jai")
        .is_file()
        .then(|| library.parent().map(Path::to_path_buf))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_module_name_with_a_dot_keeps_it_in_its_file_name() {
        assert_eq!(
            module_file(Path::new("/m/Vec.2")),
            Path::new("/m/Vec.2.jai")
        );
        assert_eq!(
            module_file(Path::new("/m/Basic")),
            Path::new("/m/Basic.jai")
        );
    }

    #[test]
    fn normalizes_lexically() {
        assert_eq!(
            normalize(Path::new("/p/src/../a/./b.jai")),
            Path::new("/p/a/b.jai")
        );
        assert_eq!(normalize(Path::new("/../a")), Path::new("/a"));
        assert_eq!(normalize(Path::new("../../a/../b")), Path::new("../../b"));
        assert_eq!(normalize(Path::new("a/../..")), Path::new(".."));
    }

    #[test]
    fn verbatim_prefixes_are_stripped_when_a_plain_form_exists() {
        assert_eq!(
            strip_verbatim(r"\\?\D:\a\jai\tests").as_deref(),
            Some(r"D:\a\jai\tests")
        );
        assert_eq!(
            strip_verbatim(r"\\?\UNC\host\share\x").as_deref(),
            Some(r"\\host\share\x")
        );
        assert_eq!(strip_verbatim(r"C:\plain"), None);
        assert_eq!(strip_verbatim("/usr/lib"), None);
        assert_eq!(strip_verbatim(r"\\?\Volume{1234}\x"), None);
        assert_eq!(strip_verbatim(r"\\?\C:\trailing dot."), None);
        assert_eq!(
            strip_verbatim(&format!(r"\\?\C:\{}", "x".repeat(300))),
            None
        );
    }

    #[test]
    fn an_unresolvable_file_is_still_named_absolutely() {
        let denied = || Err(io::Error::from(io::ErrorKind::PermissionDenied));
        // Relative to the package folder the test runs in.
        let found = real_or_absolute(Path::new("Cargo.toml"), denied()).unwrap();

        assert!(found.is_absolute());
        assert!(found.ends_with("Cargo.toml"));
        assert_eq!(real_or_absolute(Path::new("not-here.jai"), denied()), None);
    }

    #[test]
    fn a_file_whose_real_path_is_denied_is_spelled_absolutely_but_a_link_is_not() {
        let denied = || Err(io::Error::from(io::ErrorKind::PermissionDenied));
        let found = absolute_unless_link(Path::new("src/../Cargo.toml"), denied()).unwrap();

        assert!(found.is_absolute() && found.ends_with("Cargo.toml"));
        assert!(absolute_unless_link(Path::new("not-here.jai"), denied()).is_err());

        #[cfg(unix)]
        {
            let link = std::env::temp_dir().join(format!("jaic-link-{}", std::process::id()));

            std::os::unix::fs::symlink(env!("CARGO_MANIFEST_DIR"), &link).unwrap();
            let error = absolute_unless_link(&link, denied());

            std::fs::remove_file(&link).unwrap();

            assert_eq!(error.unwrap_err().kind(), io::ErrorKind::PermissionDenied);
        }
    }

    #[test]
    fn canonicalize_resolves_existing_paths_and_rejects_missing_ones() {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let real = canonicalize(manifest.join("src/../src/lib.rs")).unwrap();

        assert!(real.ends_with("src/lib.rs") || real.ends_with(r"src\lib.rs"));
        assert!(canonicalize(manifest.join("no/such/file.jai")).is_err());
    }

    #[test]
    fn a_file_keeps_its_identity_when_it_is_created() {
        let dir = std::env::temp_dir().join(format!("jaic-identity-{}", std::process::id()));
        let real = dir.join("real");

        std::fs::create_dir_all(&real).unwrap();

        // A folder reached through a link, as the temporary folder is on macOS.
        #[cfg(unix)]
        let reached = {
            let link = dir.join("link");

            let _ = std::fs::remove_file(&link);

            std::os::unix::fs::symlink(&real, &link).unwrap();
            link
        };
        #[cfg(not(unix))]
        let reached = real.clone();
        let fs = crate::filesystem::NativeFs;
        let file = reached.join("sub/new.jai");
        let before = file_identity(&fs, &file);

        std::fs::create_dir_all(real.join("sub")).unwrap();
        std::fs::write(real.join("sub/new.jai"), "main :: () {}\n").unwrap();

        let cache = CanonCache::new();
        let after = file_identity(&fs, &file);

        assert_eq!(before, after);
        assert_eq!(cache.identity(&fs, &file), after);
        assert_eq!(after, file_identity(&fs, &real.join("sub/new.jai")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_cache_keeps_resolved_paths_only() {
        let cache = CanonCache::new();
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let path = manifest.join("src/../src/lib.rs");
        let first = cache.canonicalize(&path).unwrap();

        assert_eq!(first, canonicalize(&path).unwrap());
        assert_eq!(cache.canonicalize(&path).unwrap(), first);
        let missing = manifest.join("no/such/file.jai");

        assert!(cache.canonicalize(&missing).is_err());
        assert!(cache.lookup(&missing).is_none());
        let mut calls = 0;

        for _ in 0..2 {
            let got = cache.get_or_insert_with(&missing, |p| {
                calls += 1;
                normalize(p)
            });

            assert_eq!(got, normalize(&missing));
        }

        assert_eq!(calls, 1);
        cache.clear();
        assert!(cache.lookup(&path).is_none());
    }

    #[test]
    fn the_cache_starts_over_at_its_limit() {
        let cache = CanonCache::new();

        for i in 0..=CanonCache::LIMIT {
            cache.get_or_insert_with(Path::new(&format!("/p/{i}")), std::path::Path::to_path_buf);
        }

        assert_eq!(cache.0.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_source_build_names_its_checkout_and_a_packaged_build_none() {
        let manifest = Path::new("/work/jacket/crates/jaic-syntax");

        assert_eq!(
            source_stdlib_in(false, manifest),
            Some(PathBuf::from("/work/jacket/stdlib"))
        );
        assert_eq!(source_stdlib_in(true, manifest), None);
    }

    #[test]
    fn the_library_is_found_beside_the_executable_then_in_the_source_tree() {
        let beside = [
            PathBuf::from("/opt/a/stdlib"),
            PathBuf::from("/opt/b/stdlib"),
        ];
        let source = || Some(PathBuf::from("/src/stdlib"));
        let all = |_: &Path| true;
        let none = |_: &Path| false;
        let only = |wanted: &'static str| move |dir: &Path| dir == Path::new(wanted);

        // The archive's folder wins over the checkout, the real one over nothing.
        assert_eq!(choose_stdlib(&beside, source(), &all), beside[0]);
        assert_eq!(
            choose_stdlib(&beside, source(), &only("/opt/b/stdlib")),
            beside[1]
        );
        assert_eq!(
            choose_stdlib(&beside, source(), &only("/src/stdlib")),
            PathBuf::from("/src/stdlib")
        );
        // Nothing found: a source build reports its checkout, a packaged one the folder beside it.
        assert_eq!(
            choose_stdlib(&beside, source(), &none),
            PathBuf::from("/src/stdlib")
        );
        assert_eq!(choose_stdlib(&beside, None, &none), beside[0]);
        // A packaged build never reaches for a checkout, even one that exists.
        assert_eq!(
            choose_stdlib(&beside, None, &only("/src/stdlib")),
            beside[0]
        );
    }

    #[test]
    fn the_source_of_the_library_is_named_for_a_status_line() {
        let source = Path::new("/src/stdlib");
        let beside = [PathBuf::from("/opt/jacket/stdlib")];
        let same = |a: &Path, b: &Path| a == b;
        let found = |variable: Option<&str>, chosen: &str, beside: &[PathBuf]| {
            classify_stdlib(
                variable.map(Path::new),
                Path::new(chosen),
                (beside, Some(source)),
                &same,
            )
        };

        // Found by itself or named by the variable, the checkout's folder is the checkout.
        assert_eq!(found(None, "/src/stdlib", &beside), StdlibSource::Checkout);
        assert_eq!(
            found(Some("/src/stdlib"), "/src/stdlib", &beside),
            StdlibSource::Checkout
        );
        assert_eq!(
            found(Some("/mine"), "/mine", &beside),
            StdlibSource::Variable
        );
        assert_eq!(
            found(None, "/opt/jacket/stdlib", &beside),
            StdlibSource::Executable
        );
        // A folder beside the executable that links to the checkout is still the installed layout.
        let same_folder = |_: &Path, _: &Path| true;

        assert_eq!(
            classify_stdlib(
                None,
                Path::new("/opt/jacket/stdlib"),
                (&beside, Some(source)),
                &same_folder
            ),
            StdlibSource::Executable
        );
        // `jacket` hands its own folder to the `jaic` it starts through the variable.
        assert_eq!(
            found(Some("/opt/jacket/stdlib"), "/opt/jacket/stdlib", &beside),
            StdlibSource::Executable
        );
        // A packaged build has no checkout.
        assert_eq!(
            classify_stdlib(None, Path::new("/opt/stdlib"), (&[], None), &same),
            StdlibSource::Executable
        );
    }

    #[test]
    fn a_set_jaic_stdlib_is_the_stdlib() {
        // The tools' tests always set `JAIC_STDLIB`; nothing of the build checkout stands in.
        if let Some(set) = jacket_config::env::STDLIB.os() {
            assert_eq!(default_stdlib_dir(), PathBuf::from(set));
        }
    }
}
