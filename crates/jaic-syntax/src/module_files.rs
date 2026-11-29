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
/// ```ignore
/// let files = reached_files(Path::new("Basic/module.jai"), |_| true);
/// ```
pub fn reached_files(entry: &Path, follow: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
    let mut queue = vec![canonical(entry)];
    let mut seen = BTreeSet::new();

    while let Some(file) = queue.pop() {
        if !seen.insert(file.clone()) {
            continue;
        }

        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        let parsed = crate::parser::parse_file_ide(FileId(0), &text);
        let base = file.parent().unwrap_or(Path::new("."));

        for item in ide_facts::top_level(&parsed.file) {
            let path = match item.kind {
                TopLevelKind::Load(path, _) => path,
                TopLevelKind::Import(crate::ast::Import {
                    source: crate::ast::ImportSource::File(path),
                    ..
                }) => path,
                _ => continue,
            };
            let reached = canonical(&base.join(path));

            if follow(&reached) {
                queue.push(reached);
            }
        }
    }

    seen.into_iter().filter(|f| f.is_file()).collect()
}

/// Every top-level declaration of the module whose entry is `entry`: those of each file it
/// reaches (`reached_files`), in every `#if` branch, with the visibility its scope directive gives.
///
/// ```ignore
/// let windows_only = declarations(Path::new("Windows_Registry/module.jai"));
/// ```
pub fn declarations(entry: &Path) -> Vec<Declaration> {
    let mut out = Vec::new();

    for file in reached_files(entry, |_| true) {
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
