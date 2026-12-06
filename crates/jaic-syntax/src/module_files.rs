//! The files and declarations of a module, found by parsing alone.
//!
//! The compiler reads only the `#if` branches the target takes, so a name declared for another
//! OS is in no scope it builds. `jacket doc` and `jailint`'s `broken_doc_link` need the module as
//! it is on every target: these walk each `#load` and `#import,file` in both branches of every
//! top-level `#if`.
use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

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
/// This reads what it needs from `stdlib` anew; to look up many names, ask one [`Library`].
///
/// ```ignore
/// // Extensions/Simple_Package (the extension) imports internal/simple-package, which declares
/// // `init_from_file`, and Simple_Package re-exports it.
/// assert_eq!(publishing_modules(free_module, stdlib, "init_from_file"), ["Simple_Package"]);
/// ```
pub fn publishing_modules(file: &Path, stdlib: &Path, name: &str) -> Vec<String> {
    Library::new(stdlib).publishing_modules(file, name)
}

/// The standard library's modules as links need them, read once: each module's declarations when a
/// lookup first asks for them, and the text of every module the first time a name has to be
/// searched for among all of them. Meant for one run over a fixed tree; it does not notice a
/// file that changes after it was read.
///
/// ```ignore
/// let library = Library::new(stdlib);
/// let modules = library.publishing_modules(free_module, "init_from_file");
/// ```
pub struct Library {
    stdlib: PathBuf,
    declared: RefCell<BTreeMap<PathBuf, Arc<[Declaration]>>>,
    own: RefCell<BTreeMap<PathBuf, Arc<[Declaration]>>>,
    folders: OnceCell<Vec<Folder>>,
}

/// A module of the library: the key links name it by, its entry file and the text of its files.
struct Folder {
    key: String,
    entry: PathBuf,
    dir: PathBuf,
    text: String,
}

impl Library {
    pub fn new(stdlib: &Path) -> Self {
        Self {
            stdlib: stdlib.to_path_buf(),
            declared: RefCell::default(),
            own: RefCell::default(),
            folders: OnceCell::new(),
        }
    }

    /// The modules that publish `name` to a link in a doc comment of `file` (see
    /// [`publishing_modules`]).
    pub fn publishing_modules(&self, file: &Path, name: &str) -> Vec<String> {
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
            let Some(entry) = stdlib_module_entry(&self.stdlib, module) else {
                continue;
            };

            if !self.exports(&entry, name) {
                continue;
            }

            let published = if module.starts_with("internal/") {
                self.facades_of(name)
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

    /// The declarations of the module whose entry is `entry`, read the first time.
    fn declared(&self, entry: &Path) -> Arc<[Declaration]> {
        if let Some(found) = self.declared.borrow().get(entry) {
            return Arc::clone(found);
        }

        let all: Arc<[Declaration]> = declarations(entry, Some(&self.stdlib)).into();

        self.declared
            .borrow_mut()
            .insert(entry.to_path_buf(), Arc::clone(&all));
        all
    }

    /// Whether the module at `entry` exports `name`.
    fn exports(&self, entry: &Path, name: &str) -> bool {
        self.declared(entry)
            .iter()
            .any(|d| d.name == name && d.visibility == Visibility::Export)
    }

    /// Whether the module at `entry` exports `name` from a file of its own `folder`. The
    /// `internal/` modules it re-exports are not read: nothing they declare is in its folder.
    fn exports_from_folder(&self, entry: &Path, folder: &Path, name: &str) -> bool {
        let cached = self.own.borrow().get(entry).cloned();
        let own = cached.unwrap_or_else(|| {
            let all: Arc<[Declaration]> = declarations(entry, None).into();

            self.own
                .borrow_mut()
                .insert(entry.to_path_buf(), Arc::clone(&all));
            all
        });

        own.iter().any(|d| {
            d.name == name && d.visibility == Visibility::Export && d.file.starts_with(folder)
        })
    }

    /// The modules of `stdlib` and its `Extensions` that publish `name`: they declare it in a file
    /// of their own folder, as an alias of the internal declaration or by loading it there. Only a
    /// module with `name` in the text of its files can, so the others are not parsed.
    fn facades_of(&self, name: &str) -> Vec<String> {
        let folders = self.folders.get_or_init(|| read_folders(&self.stdlib));
        let mut out = Vec::new();

        for folder in folders {
            if folder.text.contains(name)
                && self.exports_from_folder(&folder.entry, &canonical(&folder.dir), name)
            {
                out.push(folder.key.clone());
            }
        }

        out
    }
}

/// The modules of `stdlib` and of its `Extensions`, each with its files' text, in key order.
fn read_folders(stdlib: &Path) -> Vec<Folder> {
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

            if entry.is_file() {
                let mut text = String::new();

                read_jai_files(&folder, &mut text);
                out.push(Folder {
                    key: format!("{prefix}{module}"),
                    entry,
                    dir: folder,
                    text,
                });
            }
        }
    }

    out
}

/// The text of every `.jai` file below `folder`, joined.
fn read_jai_files(folder: &Path, text: &mut String) {
    let Ok(read) = std::fs::read_dir(folder) else {
        return;
    };

    for entry in read.filter_map(Result::ok) {
        let path = entry.path();

        if path.is_dir() {
            read_jai_files(&path, text);
        } else if path.extension().is_some_and(|e| e == "jai")
            && let Ok(file) = std::fs::read_to_string(&path)
        {
            text.push_str(&file);
            text.push('\n');
        }
    }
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

pub(crate) fn canonical(path: &Path) -> PathBuf {
    crate::paths::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}
