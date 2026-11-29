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
                        module.with_extension("jai"),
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

pub(crate) fn canonical(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}
