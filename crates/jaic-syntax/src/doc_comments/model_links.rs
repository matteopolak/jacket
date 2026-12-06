//! Where a link in a doc comment of a library goes: the `jaidoc:` address of a page.
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::Module;

/// The address a link's names lead to, for the library in `dir` (whose model is `model`), or
/// `None` when it names nothing.
///
/// - `name` and `name.member` of the library itself: `jaidoc:Module/name[#member]`.
/// - `Module.name` of another library of `import_dirs` or of `stdlib` (or of its `Extensions`).
/// - A bare `name` the library does not declare but a module its files import does: an
///   extension's doc comment naming the base module's procedures, which both build on through an
///   internal module. It leads to the page of the module that publishes the name.
pub(super) fn resolver<'a>(
    model: &'a Module,
    dir: &'a Path,
    stdlib: &'a Path,
    import_dirs: &'a [PathBuf],
) -> impl Fn(&[String]) -> Option<String> + 'a {
    let key = {
        let canonical = super::super::canonical(dir);
        let root = super::super::canonical(stdlib);

        canonical.strip_prefix(&root).map_or_else(
            |_| {
                canonical
                    .file_name()
                    .map_or(String::new(), |n| n.to_string_lossy().into_owned())
            },
            crate::paths::module_key,
        )
    };
    let own: BTreeSet<&str> = model
        .items
        .iter()
        .filter(|i| !i.private)
        .map(|i| i.name.as_str())
        .collect();
    let imported_from = std::cell::OnceCell::new();
    // Read once for every link of the library, not again for each.
    let library = std::cell::OnceCell::new();

    move |names: &[String]| -> Option<String> {
        let first = names.first()?;
        let at = |module: &str| match names.get(1) {
            Some(member) => format!("jaidoc:{module}/{first}#{member}"),
            None => format!("jaidoc:{module}/{first}"),
        };

        if own.contains(first.as_str()) {
            return Some(at(&key));
        }

        if let Some(other) = names.get(1) {
            // Another library's module is named by its folder alone, as the compiler finds it.
            if import_dirs
                .iter()
                .any(|dir| crate::paths::module_entry(&dir.join(first)).is_file())
            {
                return Some(format!("jaidoc:{first}/{other}"));
            }

            if crate::paths::module_entry(&stdlib.join(first)).is_file() {
                return Some(format!("jaidoc:{first}/{other}"));
            }

            if crate::paths::module_entry(&stdlib.join("Extensions").join(first)).is_file() {
                return Some(format!("jaidoc:Extensions/{first}/{other}"));
            }
        }

        let files = imported_from.get_or_init(|| {
            crate::module_files::reached_files(&crate::paths::module_entry(dir), None, |f| {
                f.starts_with(dir)
            })
        });

        let library = library.get_or_init(|| crate::module_files::Library::new(stdlib));

        files
            .iter()
            .find_map(|file| library.publishing_modules(file, first).into_iter().next())
            .map(|module| at(&module))
    }
}
