//! The folders the modules a documented library imports are looked for in.
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The import folders the compiler would use for the library at `root`: `root` itself, so its
/// modules find each other, then the project's own (`[project] import_path`, through the same
/// [`crate::compile::project_flags`] that `build` and `test` take theirs from). Nothing for the
/// standard library.
pub(super) fn import_dir(stdlib: &Path, root: &Path, project: &[OsString]) -> Vec<OsString> {
    if root == stdlib {
        return Vec::new();
    }

    let mut flags = vec!["-import_dir".into(), root.as_os_str().to_owned()];

    flags.extend(project.iter().cloned());
    flags
}

/// The folders that hold the generated modules (`Extensions/Bindings/<Name>`) a library can import: the project's builds,
/// which `flags` (of [`import_dir`]) names, then the ones shipped beside `stdlib`. A module is documented for every target
/// at once, so the builds of all of them are here.
pub(super) fn binding_folders(stdlib: &Path, flags: &[OsString]) -> Vec<PathBuf> {
    let built = flags
        .windows(2)
        .filter(|pair| pair[0] == "-bindings_dir")
        .filter_map(|pair| Some(PathBuf::from(pair[1].to_str()?.split_once('=')?.1)));
    let mut shipped: Vec<PathBuf> = stdlib
        .parent()
        .and_then(|dir| std::fs::read_dir(dir.join("bindings")).ok())
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();

    shipped.sort();
    built.chain(shipped).collect()
}
