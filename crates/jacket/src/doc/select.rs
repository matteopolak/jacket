//! Which folder a run documents, the modules in it and the `[doc]` settings that go with it.
use std::path::{Path, PathBuf};

use jacket_config::schema::Doc;

use crate::cli::DocArgs;

/// The libraries below `dir`: folders with a `module.jai`, without the library's own internals.
fn discover(dir: &Path, prefix: &str, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| !n.starts_with('.') && !matches!(n.as_str(), "internal" | "tests"))
        .collect();

    names.sort();

    for name in names {
        let id = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };

        if dir.join(&name).join("module.jai").is_file() {
            out.push(id.clone());
        }

        discover(&dir.join(&name), &id, out);
    }
}

/// What a run documents: the folder its modules' ids are relative to, and their ids.
pub(super) struct Library {
    /// The folder holding the modules.
    pub(super) root: PathBuf,
    pub(super) ids: Vec<String>,
}

/// The library at `path`: a module (its folder has a `module.jai`), with the modules below it,
/// or a folder of modules.
fn library(path: &Path) -> Result<Library, String> {
    let mut ids = Vec::new();
    let root = if path.join("module.jai").is_file() {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| format!("{} has no folder name", path.display()))?
            .to_owned();

        ids.push(name.clone());
        discover(path, &name, &mut ids);
        path.parent()
            .map(Path::to_path_buf)
            .ok_or_else(|| format!("{} has no parent folder", path.display()))?
    } else {
        discover(path, "", &mut ids);
        path.to_path_buf()
    };

    if ids.is_empty() {
        return Err(format!(
            "no modules in {}: a module is a folder with a module.jai",
            path.display()
        ));
    }

    Ok(Library {
        root,
        ids,
    })
}

fn canonical(path: &Path) -> Result<PathBuf, String> {
    jaic::canonicalize(path).map_err(|e| format!("cannot read {}: {e}", path.display()))
}

/// The folder to document and the `[doc]` settings for it, with the folder of their
/// `jacket.toml`, and the compiler flags the project adds (its import folders) followed by the
/// `flags` the user passed after `--`. Without a path, it is the library the `[doc]` of the
/// nearest `jacket.toml` names, the folder of that file when it names none, and the bundled
/// standard library outside a project. `--stdlib` (no `path`, `stdlib_only`) reads no
/// `jacket.toml`. With a path, the nearest `jacket.toml` above it
/// applies only when its `[doc]` is for that folder.
fn target(
    path: Option<&Path>,
    stdlib_only: bool,
    stdlib: &Path,
    cwd: &Path,
    flags: &[String],
) -> Result<(PathBuf, Doc, PathBuf, Vec<std::ffi::OsString>), String> {
    let mut flags = flags.to_vec();

    crate::compile::absolute_flag_paths(&mut flags, cwd);
    let user: Vec<std::ffi::OsString> = flags.into_iter().map(Into::into).collect();
    let start = match path {
        Some(path) => canonical(&cwd.join(path))?,
        None => cwd.to_path_buf(),
    };
    let from = if start.is_dir() {
        start.clone()
    } else {
        start
            .parent()
            .map_or_else(|| start.clone(), Path::to_path_buf)
    };
    // `--stdlib` is the same wherever it runs, so no project has a say in it.
    let loaded = if stdlib_only {
        None
    } else {
        jacket_config::load(&jacket_config::Disk, &from).map_err(|e| e.to_string())?
    };

    for note in loaded.iter().flat_map(|l| &l.notes) {
        eprintln!("{note}");
    }

    let debug = crate::profile::resolve(
        loaded.as_ref().map(|l| &l.config),
        jacket_config::profile::DEFAULT,
    )?;
    let mut project = crate::compile::project_flags(&user, loaded.as_ref(), &debug)?;

    project.extend(user);
    let project_dir = loaded.as_ref().map(|l| l.dir().to_path_buf());
    let found = loaded.filter(|l| !l.config.doc.is_empty()).map(|l| {
        let dir = l.dir().to_path_buf();
        let lib = dir.join(l.config.doc.path.as_deref().unwrap_or("."));

        (lib, l.config.doc, dir)
    });

    match (path, found) {
        (None, Some((lib, doc, dir))) => Ok((canonical(&lib)?, doc, dir, project)),
        (None, None) => {
            let dir = match project_dir {
                Some(dir) => canonical(&dir)?,
                None => stdlib.to_path_buf(),
            };

            Ok((dir.clone(), Doc::default(), dir, project))
        }
        (Some(_), Some((lib, doc, dir)))
            if jaic::canonicalize(&lib).ok().as_ref() == Some(&start) =>
        {
            Ok((start, doc, dir, project))
        }
        (Some(_), _) => Ok((start.clone(), Doc::default(), start, project)),
    }
}

/// What a run documents.
pub(super) struct Selection {
    /// The folder that was asked for.
    pub(super) lib: PathBuf,
    pub(super) library: Library,
    /// The `[doc]` settings that go with it, and the folder of their `jacket.toml`.
    pub(super) doc: Doc,
    pub(super) config_dir: PathBuf,
    /// The compiler flags the project and the user add.
    pub(super) project: Vec<std::ffi::OsString>,
}

/// The library `args` asks for, from `cwd`.
pub(super) fn select(args: &DocArgs, stdlib: &Path, cwd: &Path) -> Result<Selection, String> {
    let (lib, doc, config_dir, project) = target(
        args.path.as_deref(),
        args.stdlib,
        stdlib,
        cwd,
        &args.jaic_args,
    )?;
    let library = library(&lib).map_err(|error| {
        // Nothing was named, so the project may not be what was meant.
        if args.path.is_none() && !args.stdlib {
            format!("{error}\nhelp: `jacket doc --stdlib` documents the standard library")
        } else {
            error
        }
    })?;

    Ok(Selection {
        lib,
        library,
        doc,
        config_dir,
        project,
    })
}

/// The module folders of `ids` below `root`, as the patterns of `jacket.toml` in `config_dir`
/// see them.
pub(super) fn module_folders(root: &Path, ids: &[String], config_dir: &Path) -> Vec<String> {
    ids.iter()
        .map(|id| {
            let folder = root.join(id);

            jacket_config::slashed(folder.strip_prefix(config_dir).unwrap_or(&folder))
        })
        .collect()
}
