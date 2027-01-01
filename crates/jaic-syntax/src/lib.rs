//! The front of the Jai compiler: source files and positions, diagnostics, the lexer, the parser and
//! the syntax tree, plus the small utilities they share. Nothing here knows about type checking,
//! so tools that only read source (the formatter, the doc tools, parser fuzzing) build without the
//! rest of the compiler.

#[doc(hidden)]
pub mod macros;
pub mod move_alloc;

pub mod ast;
pub mod citations;
pub mod diagnostics;
mod directive_flags;
pub mod doc_comments;
pub mod docs;
pub mod few;
pub mod filesystem;
pub mod fxhash;
pub mod highlight;
pub mod intern;
pub mod knobs;
pub mod lexer;
pub mod lexicon;
pub mod lints;
pub mod module_files;
pub mod parser;
pub mod paths;
pub mod placement;
pub mod render;
pub mod shared;
pub mod source;
pub mod stdout;
pub mod suggest;
pub mod wide_float;
mod work;
pub use paths::{canonicalize, default_stdlib_dir, strip_verbatim};

/// The folder of the standard library that holds the modules only jaic has (`Uuid`,
/// `Jai_Format`, `WebGPU`, ...). It is not searched on its own: a program imports them by
/// path, as `#import "Extensions/Uuid";`, so the import itself says it is jaic-only.
pub const STDLIB_EXTENSIONS_DIR: &str = "Extensions";

/// Ordered prelude candidates, relative to the standard-library root.
/// Add new layouts here and cover their order and root recovery in the tests below.
/// `Preload.jai` is a single file at the root, for libraries laid out that way.
pub const PRELUDE_ENTRIES: &[&str] = &["prelude/module.jai", "Preload.jai"];

fn prelude_override() -> Option<std::path::PathBuf> {
    jacket_config::env::PRELUDE
        .os()
        .filter(|value| !value.is_empty())
        .map(Into::into)
}

fn prelude_paths(
    stdlib: &std::path::Path,
    entries: &[&str],
    explicit: Option<&std::path::Path>,
) -> Vec<std::path::PathBuf> {
    if let Some(path) = explicit {
        vec![stdlib.join(path)]
    } else {
        entries.iter().map(|entry| stdlib.join(entry)).collect()
    }
}

fn find_preload_with(
    fs: &dyn filesystem::FileSystem,
    stdlib: &std::path::Path,
    entries: &[&str],
    explicit: Option<&std::path::Path>,
) -> Option<std::path::PathBuf> {
    prelude_paths(stdlib, entries, explicit)
        .into_iter()
        .find(|path| fs.is_file(path))
}

/// Resolve the prelude through the compiler's filesystem, including browser files.
/// An explicit setting wins even when it names a missing file.
pub fn find_preload(
    fs: &dyn filesystem::FileSystem,
    stdlib: &std::path::Path,
) -> Option<std::path::PathBuf> {
    find_preload_with(fs, stdlib, PRELUDE_ENTRIES, prelude_override().as_deref())
}

/// Select the prelude, retaining the requested path when missing for diagnostics.
pub fn preload_path(
    fs: &dyn filesystem::FileSystem,
    stdlib: &std::path::Path,
) -> std::path::PathBuf {
    let explicit = prelude_override();

    find_preload_with(fs, stdlib, PRELUDE_ENTRIES, explicit.as_deref())
        .unwrap_or_else(|| prelude_paths(stdlib, PRELUDE_ENTRIES, explicit.as_deref()).remove(0))
}

fn enclosing_stdlib_with(
    fs: &dyn filesystem::FileSystem,
    path: &std::path::Path,
    entries: &[&str],
    explicit: Option<&std::path::Path>,
    configured: &std::path::Path,
) -> Option<std::path::PathBuf> {
    // An explicit file does not redefine the configured module root.
    if explicit.is_some() {
        return (fs.canonical(path).starts_with(fs.canonical(configured))
            && find_preload_with(fs, configured, entries, explicit).is_some())
        .then(|| configured.to_path_buf());
    }

    path.ancestors()
        .skip(1)
        .find(|dir| find_preload_with(fs, dir, entries, explicit).is_some())
        .map(std::path::Path::to_path_buf)
}

/// The nearest enclosing library, using the same prelude selection as compilation. With an
/// explicit prelude (`JAIC_PRELUDE`) the only library is `configured`, the one the tool was
/// started with.
pub fn enclosing_stdlib(
    fs: &dyn filesystem::FileSystem,
    path: &std::path::Path,
    configured: &std::path::Path,
) -> Option<std::path::PathBuf> {
    enclosing_stdlib_with(
        fs,
        path,
        PRELUDE_ENTRIES,
        prelude_override().as_deref(),
        configured,
    )
}

fn stdlib_root_with<'a>(
    preload: &'a std::path::Path,
    entries: &[&str],
) -> Option<&'a std::path::Path> {
    for entry in entries {
        if preload.ends_with(entry) {
            return preload
                .ancestors()
                .nth(std::path::Path::new(entry).components().count());
        }
    }

    preload.parent()
}

/// Recover the root of a detected prelude. Explicit selections keep their configured
/// library root in `Options`, since an external file cannot identify that root.
pub fn stdlib_root_from_preload(preload: &std::path::Path) -> Option<&std::path::Path> {
    stdlib_root_with(preload, PRELUDE_ENTRIES)
}

/// The directory the user started the tool in, for showing paths in messages (jaic itself
/// works from the main file's directory). Unset, paths are shown as they are.
static DISPLAY_BASE: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// The directory paths in messages are shown relative to, when one was set.
pub fn display_base() -> Option<&'static std::path::Path> {
    DISPLAY_BASE.get().map(std::path::PathBuf::as_path)
}

/// Set the directory paths in messages are shown relative to (once per process).
pub fn set_display_base(dir: std::path::PathBuf) {
    let _ = DISPLAY_BASE.set(dir);
}

/// The standard library roots in use (as configured and as resolved through links), so
/// messages can name its files without the machine's layout.
static DISPLAY_STDLIB: std::sync::OnceLock<Vec<std::path::PathBuf>> = std::sync::OnceLock::new();

/// Set the standard library root that messages abbreviate to `<stdlib>` (once per process).
pub fn set_display_stdlib(root: &std::path::Path) {
    let mut roots = vec![root.to_path_buf()];

    if let Ok(real) = canonicalize(root)
        && real != root
    {
        roots.push(real);
    }

    let _ = DISPLAY_STDLIB.set(roots);
}

/// The module search folders in use (`-import_dir`, a project's dependency folders), so
/// messages can name their files from the folder.
static DISPLAY_MODULES: std::sync::OnceLock<Vec<std::path::PathBuf>> = std::sync::OnceLock::new();

/// Set the module search folders messages abbreviate to `<folder name>` (once per process).
/// The standard library is set apart by [`set_display_stdlib`].
///
/// ```
/// jaic_syntax::set_display_modules(&["/p/vendor".into()]);
/// ```
pub fn set_display_modules(folders: &[std::path::PathBuf]) {
    let _ = DISPLAY_MODULES.set(folders.to_vec());
}

/// `path` as `<stdlib>/Basic/arrays.jai` when it is inside the root given to
/// [`set_display_stdlib`].
pub fn display_stdlib_path(path: &std::path::Path) -> Option<String> {
    stdlib_display_in(DISPLAY_STDLIB.get()?, path)
}

fn stdlib_display_in(roots: &[std::path::PathBuf], path: &std::path::Path) -> Option<String> {
    roots.iter().find_map(|root| {
        let rest = path.strip_prefix(root).ok()?;

        (!rest.as_os_str().is_empty()).then(|| {
            let parts: Vec<_> = rest
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect();

            format!("<stdlib>/{}", parts.join("/"))
        })
    })
}

static SHORT_FILE_NAMES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Make messages name a file by its own name only (`module.jai`), without the folders it is in
/// (`Build_Options.shorten_filenames_in_error_messages`).
pub fn set_short_file_names(on: bool) {
    SHORT_FILE_NAMES.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// `path` as the user would type it: relative to the display base when inside it; else
/// `<stdlib>/...` for a file of the standard library and `<folder>/...` for a file of another
/// module search folder, however far from the base; else relative when up to two directories
/// above the base; else as it is.
pub fn display_path(path: &std::path::Path) -> String {
    if SHORT_FILE_NAMES.load(std::sync::atomic::Ordering::Relaxed)
        && let Some(name) = path.file_name()
    {
        return name.to_string_lossy().into_owned();
    }

    // Before the project is known (a command-line error), paths read relative to where jaic
    // was started.
    let here = DISPLAY_BASE
        .get()
        .is_none()
        .then(|| std::env::current_dir().ok())
        .flatten();

    display_path_in(
        DISPLAY_BASE
            .get()
            .map(std::path::PathBuf::as_path)
            .or(here.as_deref()),
        DISPLAY_STDLIB.get().map_or(&[], Vec::as_slice),
        DISPLAY_MODULES.get().map_or(&[], Vec::as_slice),
        path,
    )
}

fn display_path_in(
    base: Option<&std::path::Path>,
    stdlib: &[std::path::PathBuf],
    modules: &[std::path::PathBuf],
    path: &std::path::Path,
) -> String {
    // A file in the project reads relative to it; a file of a library, which usually lies
    // nowhere near the project, reads relative to its module root, whatever its distance.
    base.and_then(|base| relative_from(base, path, 0))
        .or_else(|| stdlib_display_in(stdlib, path))
        .or_else(|| module_display_in(modules, path))
        .or_else(|| base.and_then(|base| relative_from(base, path, 2)))
        .unwrap_or_else(|| path.display().to_string())
}

/// `path` as `<vendor>/Json/module.jai` when it is inside the module search folder
/// `/p/vendor`: the folder's own name stands for it.
fn module_display_in(roots: &[std::path::PathBuf], path: &std::path::Path) -> Option<String> {
    roots.iter().find_map(|root| {
        let rest = path.strip_prefix(root).ok()?;
        let name = root.file_name()?.to_string_lossy();

        (!rest.as_os_str().is_empty()).then(|| {
            let parts: Vec<_> = rest
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect();

            format!("<{name}>/{}", parts.join("/"))
        })
    })
}

/// `path` as shown from `base`: relative when inside it or up to two directories above it
/// (`../lib/module.jai`), else as it is. The filesystem root never counts as one of those
/// directories.
///
/// ```
/// use std::path::Path;
/// let base = Path::new("/work/app");
/// assert_eq!(
///     jaic_syntax::display_path_from(base, Path::new("/work/lib/a.jai")),
///     "../lib/a.jai"
/// );
/// assert_eq!(
///     jaic_syntax::display_path_from(base, Path::new("/opt/a.jai")),
///     "/opt/a.jai"
/// );
/// ```
pub fn display_path_from(base: &std::path::Path, path: &std::path::Path) -> String {
    relative_from(base, path, 2).unwrap_or_else(|| path.display().to_string())
}

fn relative_from(base: &std::path::Path, path: &std::path::Path, max_up: usize) -> Option<String> {
    if path == base {
        return Some(".".to_string());
    }

    for (up, dir) in base
        .ancestors()
        .take(max_up + 1)
        .take_while(|dir| dir.parent().is_some())
        .enumerate()
    {
        if let Ok(relative) = path.strip_prefix(dir)
            && !relative.as_os_str().is_empty()
        {
            let mut shown = std::path::PathBuf::new();

            for _ in 0..up {
                shown.push("..");
            }

            let shown = shown.join(relative).display().to_string();

            // Relative paths read the same on every system; an absolute path keeps its own form.
            return Some(if cfg!(windows) {
                shown.replace('\\', "/")
            } else {
                shown
            });
        }
    }

    None
}

/// An I/O error as a lowercase phrase, without Rust's `(os error N)` suffix.
pub fn io_reason(e: &std::io::Error) -> String {
    let text = e.to_string();
    let text = text.split(" (os error").next().unwrap_or(&text);
    let mut chars = text.chars();

    match chars.next() {
        Some(c) => c.to_lowercase().chain(chars).collect(),
        None => text.to_string(),
    }
}

/// The error for a standard library directory without a bootstrap entry.
pub fn missing_stdlib(dir: &std::path::Path) -> Option<String> {
    if find_preload(&filesystem::NativeFs, dir).is_some() {
        return None;
    }

    Some(missing_stdlib_message(
        dir,
        PRELUDE_ENTRIES,
        prelude_override().as_deref(),
        paths::source_stdlib().as_deref(),
    ))
}

fn missing_stdlib_message(
    dir: &std::path::Path,
    entries: &[&str],
    explicit: Option<&std::path::Path>,
    source: Option<&std::path::Path>,
) -> String {
    let mut paths = prelude_paths(dir, entries, None);

    if let Some(explicit) = explicit {
        paths.insert(0, dir.join(explicit));
    }

    let source_note = match source {
        Some(source) if source == dir => format!(
            "; this build was made from a source tree, whose `stdlib` folder is expected at {} \
             (restore it or rebuild from the current checkout)",
            source.display()
        ),
        _ => String::new(),
    };

    format!(
        "cannot find the standard library (looked for prelude {})\n\
         note: keep the `stdlib` folder from the release archive next to the executable (a \
         symlink to the executable is fine), or set JAIC_STDLIB to its path; \
         JAIC_PRELUDE selects a file instead of automatic detection{source_note}",
        paths
            .iter()
            .map(|path| path.display().to_string())
            .collect::<Vec<_>>()
            .join(", ")
    )
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{PRELUDE_ENTRIES, enclosing_stdlib};
    use super::{
        enclosing_stdlib_with, find_preload_with, missing_stdlib_message, stdlib_root_with,
    };
    use crate::filesystem::VirtualFs;

    #[test]
    fn stdlib_files_show_under_the_stdlib_marker() {
        use std::path::PathBuf;

        use super::display_path_in;

        let stdlib = [PathBuf::from("/opt/jacket/stdlib")];
        let file = Path::new("/opt/jacket/stdlib/Basic/arrays.jai");
        let work = Path::new("/work/app");

        assert_eq!(
            display_path_in(Some(work), &stdlib, &[], file),
            "<stdlib>/Basic/arrays.jai"
        );
        assert_eq!(
            display_path_in(None, &stdlib, &[], file),
            "<stdlib>/Basic/arrays.jai"
        );
        // The root itself and unrelated or sibling-named paths are not library files.
        assert_eq!(
            display_path_in(None, &stdlib, &[], Path::new("/opt/jacket/stdlib")),
            "/opt/jacket/stdlib"
        );
        assert_eq!(
            display_path_in(None, &stdlib, &[], Path::new("/opt/jacket/stdlib2/a.jai")),
            "/opt/jacket/stdlib2/a.jai"
        );
        // A file under the display base is relative even when the library is there too.
        let inside = Path::new("/opt/jacket/stdlib/a.jai");

        assert_eq!(
            display_path_in(Some(Path::new("/opt/jacket")), &stdlib, &[], inside),
            "stdlib/a.jai"
        );
        // Without a library set, paths are unchanged.
        assert_eq!(
            display_path_in(Some(work), &[], &[], file),
            file.display().to_string()
        );
    }

    #[test]
    fn library_files_show_from_their_root_even_when_the_base_is_near() {
        use std::path::PathBuf;

        use super::display_path_in;

        let stdlib = [PathBuf::from("/work/jacket/stdlib")];
        let modules = [PathBuf::from("/work/vendor")];
        let base = Some(Path::new("/work/work/app"));
        let show = |path: &str| display_path_in(base, &stdlib, &modules, Path::new(path));

        // The library is two levels above the project: still named from its root.
        assert_eq!(
            display_path_in(
                Some(Path::new("/work/jacket/work")),
                &stdlib,
                &[],
                Path::new("/work/jacket/stdlib/Basic/apollo.jai")
            ),
            "<stdlib>/Basic/apollo.jai"
        );
        assert_eq!(
            show("/work/vendor/Json/module.jai"),
            "<vendor>/Json/module.jai"
        );
        // The project keeps its relative form, siblings up to two levels away too.
        assert_eq!(show("/work/work/app/src/a.jai"), "src/a.jai");
        assert_eq!(show("/work/work/other/a.jai"), "../other/a.jai");
        // Anything else is absolute.
        assert_eq!(show("/opt/else/a.jai"), "/opt/else/a.jai");
        // A module folder inside the project reads as the project's own file.
        assert_eq!(
            display_path_in(
                base,
                &stdlib,
                &[PathBuf::from("/work/work/app/modules")],
                Path::new("/work/work/app/modules/Json/module.jai")
            ),
            "modules/Json/module.jai"
        );
    }

    #[test]
    fn candidate_order_and_both_layouts_share_root_detection() {
        let mut fs = VirtualFs::default();

        fs.insert("/lib/Base.jai", b"".as_slice());
        fs.insert("/lib/prelude/module.jai", b"".as_slice());

        for entries in [
            vec!["Base.jai", "prelude/module.jai"],
            vec!["prelude/module.jai", "Base.jai"],
        ] {
            let selected = find_preload_with(&fs, Path::new("/lib"), &entries, None).unwrap();

            assert_eq!(selected, Path::new("/lib").join(entries[0]));
            assert_eq!(
                stdlib_root_with(&selected, &entries),
                Some(Path::new("/lib"))
            );
            assert_eq!(
                enclosing_stdlib_with(
                    &fs,
                    Path::new("/lib/internal/file.jai"),
                    &entries,
                    None,
                    Path::new("/other")
                ),
                Some("/lib".into())
            );
        }

        assert_eq!(
            find_preload_with(&fs, Path::new("/lib"), &["absent.jai", "Base.jai"], None),
            Some("/lib/Base.jai".into())
        );
        assert_eq!(
            find_preload_with(
                &fs,
                Path::new("/lib"),
                &["Base.jai"],
                Some(Path::new("missing.jai"))
            ),
            None
        );
    }

    #[test]
    fn a_root_preload_file_is_detected_after_the_prelude_folder() {
        let mut fs = VirtualFs::default();

        fs.insert("/lib/Preload.jai", b"".as_slice());
        let selected = find_preload_with(&fs, Path::new("/lib"), PRELUDE_ENTRIES, None).unwrap();

        assert_eq!(selected, Path::new("/lib/Preload.jai"));
        assert_eq!(
            stdlib_root_with(&selected, PRELUDE_ENTRIES),
            Some(Path::new("/lib"))
        );
        assert_eq!(
            enclosing_stdlib_with(
                &fs,
                Path::new("/lib/Basic/module.jai"),
                PRELUDE_ENTRIES,
                None,
                Path::new("/other")
            ),
            Some("/lib".into())
        );
        fs.insert("/lib/prelude/module.jai", b"".as_slice());
        assert_eq!(
            find_preload_with(&fs, Path::new("/lib"), PRELUDE_ENTRIES, None),
            Some("/lib/prelude/module.jai".into())
        );
    }

    #[test]
    fn relative_override_finds_an_enclosing_root_file() {
        let mut fs = VirtualFs::default();

        fs.insert("/lib/Base.jai", b"".as_slice());
        assert_eq!(
            enclosing_stdlib_with(
                &fs,
                Path::new("/lib/internal/file.jai"),
                PRELUDE_ENTRIES,
                Some(Path::new("Base.jai")),
                Path::new("/lib")
            ),
            Some("/lib".into())
        );
    }

    #[test]
    fn external_prelude_keeps_the_configured_library_root() {
        let mut fs = VirtualFs::default();

        fs.insert("/external/Base.jai", b"".as_slice());
        let entries = ["prelude/module.jai"];
        let explicit = Some(Path::new("/external/Base.jai"));

        assert_eq!(
            enclosing_stdlib_with(
                &fs,
                Path::new("/lib/internal/file.jai"),
                &entries,
                explicit,
                Path::new("/lib")
            ),
            Some("/lib".into())
        );
        assert_eq!(
            enclosing_stdlib_with(
                &fs,
                Path::new("/app/main.jai"),
                &entries,
                explicit,
                Path::new("/lib")
            ),
            None
        );
        assert_eq!(
            enclosing_stdlib_with(
                &fs,
                Path::new("/external/Base.jai"),
                &entries,
                explicit,
                Path::new("/lib")
            ),
            None
        );
    }

    #[test]
    fn missing_message_is_an_error_line_and_a_note_with_the_next_step() {
        let message = missing_stdlib_message(Path::new("/lib"), &["Base.jai"], None, None);
        let (error, note) = message.split_once("\nnote: ").expect(&message);

        assert!(
            error.starts_with("cannot find the standard library"),
            "{message}"
        );
        assert!(!error.contains('\n'), "{message}");
        assert!(note.contains("JAIC_STDLIB"), "{message}");
    }

    #[test]
    fn a_missing_source_stdlib_names_the_folder_to_restore() {
        let message = missing_stdlib_message(
            Path::new("/src/stdlib"),
            &["Base.jai"],
            None,
            Some(Path::new("/src/stdlib")),
        )
        .replace('\\', "/");

        assert!(message.contains("expected at /src/stdlib"), "{message}");
        assert!(message.contains("JAIC_STDLIB"), "{message}");

        // A library chosen elsewhere gets no claim about the source tree.
        let other = missing_stdlib_message(
            Path::new("/lib"),
            &["Base.jai"],
            None,
            Some(Path::new("/src/stdlib")),
        );

        assert!(!other.contains("source tree"), "{other}");
    }

    #[test]
    fn missing_message_lists_candidates_and_explicit_path() {
        let message = missing_stdlib_message(
            Path::new("/lib"),
            &["prelude/module.jai", "Base.jai"],
            Some(Path::new("missing.jai")),
            None,
        )
        // Windows joins with `\`.
        .replace('\\', "/");

        for path in [
            "/lib/prelude/module.jai",
            "/lib/Base.jai",
            "/lib/missing.jai",
            "JAIC_PRELUDE",
        ] {
            assert!(message.contains(path), "{message}");
        }
    }

    #[test]
    fn a_file_inside_a_stdlib_finds_that_stdlib() {
        let stdlib = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../stdlib");
        let file = stdlib.join("internal/allocation/unmapping.jai");
        let found = enclosing_stdlib(
            &crate::filesystem::NativeFs,
            &file,
            &crate::default_stdlib_dir(),
        )
        .unwrap();

        assert_eq!(found, stdlib);
        let outside = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/lib.rs");

        assert_eq!(
            enclosing_stdlib(
                &crate::filesystem::NativeFs,
                &outside,
                &crate::default_stdlib_dir()
            ),
            None
        );
    }
}
