//! The doc comments of a library, read from its parsed files: the docs above each declaration
//! (also those inside top-level `#if` branches) and the comment that opens a module. `jaic
//! -doc_comments DIR` prints them for `jacket test` to run the examples in them.
//!
//! The library is the module's entry and the files of its folder that the entry reaches by
//! `#load` and `#import,file` (`own_files`), then every file those `#load` (except the files of
//! another public module of the standard library, which that module documents), and the
//! `internal/...` modules of the standard library that those
//! files import, and the ones those import in turn: a private module cannot be imported by a
//! program, so its examples run under the public library that reaches it.
use crate::docs::{self, Resolver};
mod forward;
mod gaps;
mod model;
mod refs;
use std::collections::{BTreeSet, VecDeque};
use std::path::{Path, PathBuf};

pub use gaps::{Entry as GapEntry, gaps, records as gap_records};
pub use model::{
    BareBuild, Dependency, Expander, bare_build, generated_origin, generated_path,
    module_platforms, print_expanding as model_json_expanding,
};

use crate::module_files::canonical;
use crate::parser::ide_facts::{self, TopLevelKind};
use crate::source::FileId;

/// One doc comment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LibraryDoc {
    /// The file the comment is in.
    pub file: PathBuf,
    /// The line of the first line of `text`.
    pub line: usize,
    /// The constant it documents, or `None` for a module's opening comment.
    pub symbol: Option<String>,
    /// The comment's text with its comment markers removed.
    pub text: String,
    /// What the constant renames when `text` is the docs of that, not its own (`Impl.hello`).
    /// The examples in such a comment run under the target, not once more under the alias.
    pub forwarded: Option<String>,
}

/// The files of the module in `dir`: its entry and the files of the folder it reaches through
/// `#load` and `#import,file` (and through the standard library's `internal/` modules it
/// re-exports, whose files in the folder count), in either branch of a top-level `#if`, in path
/// order. Files in `tests/`, `benches/`, hidden folders and nested modules are left out. A file in the folder that
/// nothing reaches is not part of the module: the compiler never reads it, so the language
/// server, `jailint` and the docs all see none of its names.
fn own_files(dir: &Path, stdlib: &Path) -> Vec<PathBuf> {
    let root = canonical(dir);
    let inside = |file: &Path| {
        let Ok(relative) = file.strip_prefix(&root) else {
            return false;
        };
        let mut at = root.clone();
        let mut parts = relative.components().peekable();
        let mut top = true;

        while let Some(part) = parts.next() {
            if parts.peek().is_none() {
                break;
            }

            at.push(part);
            let skipped = top && (part.as_os_str() == "tests" || part.as_os_str() == "benches");

            if skipped || crate::paths::is_hidden(&at) || crate::paths::module_entry(&at).is_file()
            {
                return false;
            }

            top = false;
        }

        !crate::paths::is_hidden(file)
    };

    crate::module_files::reached_files(&crate::paths::module_entry(dir), Some(stdlib), inside)
}

/// Every doc comment of the library in `dir`, in the order its files are reached. `stdlib` is
/// where the `internal/` modules are. Imports are found in the library, then `import_dirs`, then
/// `stdlib`.
pub fn library_docs(dir: &Path, stdlib: &Path, import_dirs: &[PathBuf]) -> Vec<LibraryDoc> {
    let own = own_files(dir, stdlib);
    let module_file = canonical(&crate::paths::module_entry(dir));
    let mut queue: VecDeque<PathBuf> = own.into_iter().collect();
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    let root = canonical(dir);
    let stdlib_root = canonical(stdlib);
    let internal = stdlib_root.join("internal");
    // A file in another public module of the standard library is that module's to document,
    // even when an `internal/` module this library reaches loads it.
    let owned_elsewhere = |file: &Path| {
        file.starts_with(&stdlib_root) && !file.starts_with(&internal) && !file.starts_with(&root)
    };

    while let Some(file) = queue.pop_front() {
        let file = canonical(&file);

        if owned_elsewhere(&file) || !seen.insert(file.clone()) {
            continue;
        }

        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        let parsed = crate::parser::parse_file_ide(FileId(0), &text);
        let base = file.parent().unwrap_or(Path::new("."));
        let mut documented_from = None;
        let mut files = forward::Files::new(stdlib).with_import_dirs(import_dirs);

        for item in ide_facts::top_level(&parsed.file) {
            match item.kind {
                TopLevelKind::Decl(decl) if decl.kind == crate::ast::DeclKind::Const => {
                    let start = item.span.start as usize;
                    let Some(name) = decl.names.first() else {
                        continue;
                    };

                    if let Some(found) = docs::located_above(&text, start) {
                        documented_from = Some(found.line);
                        out.push(LibraryDoc {
                            file: file.clone(),
                            line: found.line,
                            symbol: Some(name.name.as_str().to_owned()),
                            text: found.text,
                            forwarded: None,
                        });
                    } else if let Some(path) = docs::alias_target(&text, name.span.start as usize) {
                        let (site, at) =
                            docs::docs_site(&mut files, file.clone(), name.span.start as usize);
                        let target = files
                            .text(&site)
                            .filter(|_| (&site, at) != (&file, name.span.start as usize));

                        if let Some(found) = target.and_then(|t| docs::located_above(&t, at)) {
                            out.push(LibraryDoc {
                                file: file.clone(),
                                line: text[..start].matches('\n').count() + 1,
                                symbol: Some(name.name.as_str().to_owned()),
                                text: found.text,
                                forwarded: Some(path.join(".")),
                            });
                        }
                    }
                }
                TopLevelKind::Load(path, _) => {
                    let loaded = base.join(path);

                    if loaded.is_file() {
                        queue.push_back(loaded);
                    }
                }
                TopLevelKind::Import(import) => {
                    if let crate::ast::ImportSource::Module(name) = &import.source
                        && name.starts_with("internal/")
                    {
                        let base = stdlib.join(&**name);
                        let found = [
                            crate::paths::module_file(&base),
                            crate::paths::module_entry(&base),
                        ]
                        .into_iter()
                        .find(|p| p.is_file());

                        queue.extend(found);
                    }
                }
                _ => {}
            }
        }

        // Only the module's own file documents the module, and a comment that sits directly
        // above its first declaration documents that declaration instead.
        if file == module_file
            && let Some(opening) = docs::opening(&text)
            && documented_from != Some(opening.line)
        {
            out.push(LibraryDoc {
                file: file.clone(),
                line: opening.line,
                symbol: None,
                text: opening.text,
                forwarded: None,
            });
        }
    }

    out
}

/// `field` with `\`, tab, newline and carriage return written as escapes, so a record is one
/// line of tab-separated fields.
fn escape(field: &str) -> String {
    let mut out = String::with_capacity(field.len());

    for c in field.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }

    out
}

/// The records `jaic -doc_comments` prints: `file<TAB>line<TAB>symbol<TAB>text<TAB>forwarded`,
/// one per doc comment, with the symbol empty for a module's own docs, the text escaped (`\n`
/// for a newline, `\t`, `\r` and `\\`) and `forwarded` empty unless the text is the target's
/// docs shown on an alias (the name it renames).
pub fn records(docs: &[LibraryDoc]) -> String {
    let mut out = String::new();

    for doc in docs {
        out.push_str(&escape(&doc.file.to_string_lossy()));
        out.push('\t');
        out.push_str(&doc.line.to_string());
        out.push('\t');
        out.push_str(&escape(doc.symbol.as_deref().unwrap_or("")));
        out.push('\t');
        out.push_str(&escape(&doc.text));
        out.push('\t');
        out.push_str(&escape(doc.forwarded.as_deref().unwrap_or("")));
        out.push('\n');
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library(files: &[(&str, &str)]) -> PathBuf {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "jaic-doc-comments-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);

        for (name, text) in files {
            let path = dir.join(name);

            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }

        dir
    }

    #[test]
    fn declarations_in_if_branches_and_with_long_headers_have_docs() {
        let dir = library(&[
            (
                "module.jai",
                "// The module.\n\n#load \"more.jai\";\n\n#if OS == .LINUX {\n    // Linux only.\n    only_here :: () {}\n}\n\n// Spread over lines.\nsplit :: (\n    s: string,\n    on: string,\n) -> int { return 0; }\n",
            ),
            ("more.jai", "// Loaded.\nextra :: 1;\n"),
            ("tests/t.jai", "// Not read.\nt :: 1;\n"),
        ]);
        let found = library_docs(&dir, Path::new("/nowhere"), &[]);
        let described: Vec<(Option<&str>, &str)> = found
            .iter()
            .map(|d| (d.symbol.as_deref(), d.text.as_str()))
            .collect();

        assert_eq!(
            described,
            [
                (Some("only_here"), "Linux only."),
                (Some("split"), "Spread over lines."),
                (None, "The module."),
                (Some("extra"), "Loaded."),
            ]
        );
        assert_eq!(found[1].line, 10);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn private_modules_are_reached_through_the_ones_that_import_them() {
        let std = library(&[
            (
                "internal/outer/module.jai",
                "#load \"parts.jai\";\nInner :: #import \"internal/inner\";\n",
            ),
            (
                "internal/outer/parts.jai",
                "// Outer part.\nouter_part :: 1;\n",
            ),
            (
                "internal/inner/module.jai",
                "// Inner item.\ninner_item :: 2;\n",
            ),
        ]);
        let dir = library(&[
            ("module.jai", "Outer :: #import \"internal/outer\";\n"),
            ("only.jai", "x :: 1;\n"),
        ]);
        let found = library_docs(&dir, &std, &[]);
        let names: Vec<_> = found.iter().filter_map(|d| d.symbol.as_deref()).collect();

        assert_eq!(names, ["outer_part", "inner_item"]);
        let _ = std::fs::remove_dir_all(dir);
        let _ = std::fs::remove_dir_all(std);
    }

    #[test]
    fn a_public_modules_file_that_a_private_module_loads_stays_with_its_module() {
        let std = library(&[
            (
                "internal/bind/module.jai",
                "#load \"../../Pub/helpers.jai\";\n// Bound.\nbound :: 1;\n",
            ),
            ("Pub/module.jai", "B :: #import \"internal/bind\";\n"),
            ("Pub/helpers.jai", "// Helper.\nhelper :: 2;\n"),
        ]);
        let dir = library(&[("module.jai", "B :: #import \"internal/bind\";\n")]);
        let names = |found: Vec<LibraryDoc>| -> Vec<String> {
            found.into_iter().filter_map(|d| d.symbol).collect()
        };

        assert_eq!(names(library_docs(&dir, &std, &[])), ["bound"]);
        assert_eq!(
            names(library_docs(&std.join("Pub"), &std, &[])),
            ["helper", "bound"]
        );
        let _ = std::fs::remove_dir_all(dir);
        let _ = std::fs::remove_dir_all(std);
    }

    fn described(found: &[LibraryDoc]) -> Vec<(String, &str, Option<&str>)> {
        found
            .iter()
            .filter_map(|d| {
                let file = d.file.file_name()?.to_string_lossy().into_owned();

                Some((
                    format!("{file}:{}", d.symbol.as_deref()?),
                    d.text.lines().next()?,
                    d.forwarded.as_deref(),
                ))
            })
            .collect()
    }

    #[test]
    fn an_alias_shows_the_docs_of_its_target_unless_it_has_its_own() {
        let dir = library(&[
            (
                "module.jai",
                "Impl :: #import,file \"impl.jai\";\n\nhello :: Impl.hello;\n\n// Mine.\ncount :: Impl.count;\n\nTwice :: hello;\nbare :: Impl.bare;\n",
            ),
            (
                "impl.jai",
                "// Greets.\n//\n// ```jai\n// hello();\n// ```\nhello :: () {}\n\n// Counts.\ncount :: () {}\n\nbare :: () {}\n",
            ),
        ]);
        let found = library_docs(&dir, Path::new("/nowhere"), &[]);

        assert_eq!(
            described(&found),
            [
                ("impl.jai:hello".to_string(), "Greets.", None),
                ("impl.jai:count".to_string(), "Counts.", None),
                (
                    "module.jai:hello".to_string(),
                    "Greets.",
                    Some("Impl.hello")
                ),
                ("module.jai:count".to_string(), "Mine.", None),
                ("module.jai:Twice".to_string(), "Greets.", Some("hello")),
            ]
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_examples_of_a_forwarded_doc_are_listed_once_under_the_target() {
        let dir = library(&[
            (
                "module.jai",
                "Impl :: #import,file \"impl.jai\";\nhello :: Impl.hello;\nhi :: Impl.hello;\n",
            ),
            (
                "impl.jai",
                "// Greets.\n//\n// ```jai\n// hello();\n// ```\nhello :: () {}\n",
            ),
            ("more.jai", "// Loaded.\nextra :: 1;\n"),
            ("other.jai", "// Loaded.\nmore :: 2;\n"),
        ]);
        let found = library_docs(&dir, Path::new("/nowhere"), &[]);
        let records = records(&found);
        let fences = |record: &&str| record.matches("\\n```jai").count();
        let runnable: Vec<&str> = records
            .lines()
            .filter(|r| r.split('\t').nth(4).is_some_and(str::is_empty))
            .collect();

        assert_eq!(runnable.iter().map(fences).sum::<usize>(), 1, "{records}");
        assert_eq!(
            records.lines().map(|r| fences(&r)).sum::<usize>(),
            3,
            "{records}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn records_escape_the_text() {
        let doc = LibraryDoc {
            file: PathBuf::from("/a.jai"),
            line: 3,
            symbol: Some("f".into()),
            text: "one\ttwo\nthree\\".into(),
            forwarded: None,
        };

        assert_eq!(records(&[doc]), "/a.jai\t3\tf\tone\\ttwo\\nthree\\\\\t\n");
    }

    #[test]
    fn an_alias_of_a_module_in_an_import_dir_shows_its_docs() {
        let dir = library(&[
            (
                "lib/module.jai",
                "Shapes :: #import \"Shapes\";\n\nmake :: Shapes.make;\n",
            ),
            ("more/Shapes/module.jai", "// Makes one.\nmake :: () {}\n"),
        ]);
        let (lib, more) = (dir.join("lib"), vec![dir.join("more")]);
        let without = library_docs(&lib, Path::new("/nowhere"), &[]);

        assert!(without.iter().all(|d| d.symbol.is_none()), "{without:?}");
        let found = library_docs(&lib, Path::new("/nowhere"), &more);

        assert_eq!(
            described(&found),
            [(
                "module.jai:make".to_string(),
                "Makes one.",
                Some("Shapes.make")
            )]
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
