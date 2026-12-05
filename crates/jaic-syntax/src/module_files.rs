//! The files and declarations of a module, found by parsing alone.
//!
//! The compiler reads only the `#if` branches the target takes, so a name declared for another
//! OS is in no scope it builds. `jacket doc` and `jailint`'s `broken_doc_link` need the module as
//! it is on every target: these walk each `#load` and `#import,file` in both branches of every
//! top-level `#if`.
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::parser::ide_facts::{self, TopLevelKind, Visibility};
use crate::source::FileId;

/// A top-level declaration of a module, in whichever `#if` branch it is written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Declaration {
    pub name: String,
    /// The file it is declared in (canonical).
    pub file: PathBuf,
    pub visibility: Visibility,
}

/// The files `entry` reaches through `#load` and `#import,file`, in either branch of a
/// top-level `#if`, `entry` included and in path order. A file is followed only when `follow`
/// accepts its canonical path.
///
/// A module that re-exports one of the standard library's `internal/` modules
/// (`using Api :: #import "internal/api"`) is its facade: the internal module's entry is read
/// from `stdlib` and so are the internal modules it imports, and the files they load count as the
/// module's own when `follow` accepts them. The internal entries are not in the result.
///
/// ```ignore
/// let files = reached_files(Path::new("Basic/module.jai"), None, |_| true);
/// ```
pub fn reached_files(
    entry: &Path,
    stdlib: Option<&Path>,
    follow: impl Fn(&Path) -> bool,
) -> Vec<PathBuf> {
    let mut queue = vec![(canonical(entry), true)];
    let mut seen = BTreeSet::new();
    let mut kept = BTreeSet::new();

    while let Some((file, own)) = queue.pop() {
        if own {
            kept.insert(file.clone());
        }

        if !seen.insert(file.clone()) {
            continue;
        }

        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        let parsed = crate::parser::parse_file_ide(FileId(0), &text);
        let base = file.parent().unwrap_or(Path::new("."));

        for item in ide_facts::top_level(&parsed.file) {
            let reached = match item.kind {
                TopLevelKind::Load(path, _) => base.join(path),
                TopLevelKind::Import(crate::ast::Import {
                    source: crate::ast::ImportSource::File(path),
                    ..
                }) => base.join(AsRef::<str>::as_ref(&path)),
                TopLevelKind::Import(crate::ast::Import {
                    source: crate::ast::ImportSource::Module(name),
                    ..
                }) if name.starts_with("internal/") => {
                    let Some(stdlib) = stdlib else {
                        continue;
                    };
                    let module = stdlib.join(&**name);
                    let found = [
                        crate::paths::module_file(&module),
                        crate::paths::module_entry(&module),
                    ]
                    .into_iter()
                    .find(|p| p.is_file());

                    if let Some(found) = found {
                        queue.push((canonical(&found), false));
                    }

                    continue;
                }
                _ => continue,
            };
            let reached = canonical(&reached);

            if follow(&reached) {
                queue.push((reached, true));
            } else if !own {
                queue.push((reached, false));
            }
        }
    }

    kept.into_iter().filter(|f| f.is_file()).collect()
}

/// Every top-level declaration of the module whose entry is `entry`: those of each file it
/// reaches (`reached_files`, which reads the `internal/` modules it re-exports from `stdlib`), in
/// every `#if` branch, with the visibility its scope directive gives.
///
/// ```ignore
/// let windows_only = declarations(Path::new("Windows_Registry/module.jai"), Some(stdlib));
/// ```
pub fn declarations(entry: &Path, stdlib: Option<&Path>) -> Vec<Declaration> {
    let mut out = Vec::new();

    for file in reached_files(entry, stdlib, |_| true) {
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        let parsed = crate::parser::parse_file_ide(FileId(0), &text);

        for item in ide_facts::top_level(&parsed.file) {
            let TopLevelKind::Decl(decl) = item.kind else {
                continue;
            };

            for name in &decl.names {
                out.push(Declaration {
                    name: name.name.to_string(),
                    file: file.clone(),
                    visibility: item.visibility,
                });
            }
        }
    }

    out
}

/// The modules a link in a doc comment of `file` can reach by a bare `name`: the modules `file`
/// imports (`Impl :: #import "internal/api"`, in either branch of a top-level `#if`) that export
/// `name`, named by the module that publishes it, as `Module` or `Extensions/Module`. A module of
/// the standard library's `internal/` is not published itself: the modules that re-export it
/// stand for it, those that export `name` from it.
///
/// ```ignore
/// // Extensions/Simple_Package (the extension) imports internal/simple-package, which declares
/// // `init_from_file`, and Simple_Package re-exports it.
/// assert_eq!(publishing_modules(free_module, stdlib, "init_from_file"), ["Simple_Package"]);
/// ```
pub fn publishing_modules(file: &Path, stdlib: &Path, name: &str) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(file) else {
        return Vec::new();
    };
    let parsed = crate::parser::parse_file_ide(FileId(0), &text);
    let mut out = Vec::new();

    for item in ide_facts::top_level(&parsed.file) {
        let TopLevelKind::Import(crate::ast::Import {
            source: crate::ast::ImportSource::Module(module),
            ..
        }) = item.kind
        else {
            continue;
        };
        let module: &str = module;
        let Some(entry) = stdlib_module_entry(stdlib, module) else {
            continue;
        };

        if !exports(&entry, stdlib, name, None) {
            continue;
        }

        let published = if module.starts_with("internal/") {
            facades_of(stdlib, name)
        } else {
            vec![module.to_owned()]
        };

        for key in published {
            if !out.contains(&key) {
                out.push(key);
            }
        }
    }

    out
}

/// The entry file of the module `name` below `stdlib`: a folder with a `module.jai`, or a file.
fn stdlib_module_entry(stdlib: &Path, name: &str) -> Option<PathBuf> {
    let module = stdlib.join(name);

    [
        crate::paths::module_file(&module),
        crate::paths::module_entry(&module),
    ]
    .into_iter()
    .find(|p| p.is_file())
}

/// Whether the module at `entry` exports `name`, declared in a file below `within` when given.
fn exports(entry: &Path, stdlib: &Path, name: &str, within: Option<&Path>) -> bool {
    declarations(entry, Some(stdlib)).iter().any(|d| {
        d.name == name
            && d.visibility == Visibility::Export
            && within.is_none_or(|dir| d.file.starts_with(dir))
    })
}

/// The modules of `stdlib` and its `Extensions` that publish `name`: they declare it in a file of
/// their own folder, as an alias of the internal declaration or by loading it there.
fn facades_of(stdlib: &Path, name: &str) -> Vec<String> {
    let mut out = Vec::new();

    for (parent, prefix) in [
        (stdlib.to_path_buf(), ""),
        (stdlib.join("Extensions"), "Extensions/"),
    ] {
        let Ok(read) = std::fs::read_dir(&parent) else {
            continue;
        };
        let mut found: Vec<String> = read
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n != "internal" && n != "Extensions")
            .collect();

        found.sort();

        for module in found {
            let folder = parent.join(&module);
            let entry = crate::paths::module_entry(&folder);

            if entry.is_file() && exports(&entry, stdlib, name, Some(&canonical(&folder))) {
                out.push(format!("{prefix}{module}"));
            }
        }
    }

    out
}

pub(crate) fn canonical(path: &Path) -> PathBuf {
    crate::paths::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}
