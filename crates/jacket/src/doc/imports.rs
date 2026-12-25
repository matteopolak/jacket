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
/// which `flags` (of [`import_dir`]) names, then the ones shipped beside `stdlib`, the default declarations last. A module is documented for every target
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

    // A build comes before the declarations every target can use, as it does in a compile.
    let default = jaic::project::default_bindings_dir(stdlib);

    shipped.sort_by_key(|dir| (Some(dir) == default.as_ref(), dir.clone()));
    built.chain(shipped).collect()
}

/// How to get each generated module that the documented `modules` import and none of `folders` holds: its types have no page
/// until then.
pub(super) fn not_built(
    stdlib: &Path,
    modules: &[super::model::Module],
    folders: &[PathBuf],
) -> Result<Vec<String>, String> {
    let files: Vec<PathBuf> = modules
        .iter()
        .map(|module| PathBuf::from(&module.file))
        .collect();
    let shipped = stdlib.parent().unwrap_or(stdlib).join("bindings");

    Ok(jacket_dep::dep::not_built(&files, stdlib, folders)?
        .iter()
        .map(|recipe| {
            format!(
                "`{}` is not built: run `jacket dep fill {} --out {}`",
                recipe.import(),
                recipe.name(),
                shipped.display()
            )
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_declarations_are_the_last_binding_folder() {
        let dir = test_support::TempDir::new("doc-binding-folders");
        let stdlib = dir.path().join("stdlib");

        for name in ["any", "linux-x64", "windows-x64"] {
            std::fs::create_dir_all(dir.path().join("bindings").join(name)).unwrap();
        }

        let names: Vec<_> = binding_folders(&stdlib, &[])
            .iter()
            .map(|path| path.file_name().unwrap().to_owned())
            .collect();

        assert_eq!(names, ["linux-x64", "windows-x64", "any"]);
    }
}
