//! Which public declarations of a library have docs and an example, for `jaic -doc_gaps` and
//! the check that no new public declaration of the standard library goes undocumented.
//!
//! Public means what an importer of the module can name: a procedure, struct, enum, alias,
//! `#type` alias, constant or variable at the top level of the module's files (the ones
//! `#load`ed too) that is not under `#scope_file` or `#scope_module`. Docs are the ones the
//! editor shows, so an alias of a documented declaration counts as documented
//! (`docs::docs_site`). Fields and enum members are not listed. The parameters in the module's own
//! `#module_parameters` are: an importer writes their names.
//!
//! Modules that are only `#import`ed are not public (they are reached through aliases, and the
//! alias is listed). Generated files and files that export foreign procedures mirror a native API
//! and are skipped; keep hand-written helpers in their own file. A file is generated when its first
//! line starts with `// Generated`; one starting with `// Binding names written by hand` holds the
//! names the generator cannot write and counts as part of the binding. A private foreign helper
//! under `#scope_file` or `#scope_module` does not make its file a binding.
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::forward::Files;
use crate::ast::{DeclKind, UsingFilter};
use crate::docs;
use crate::parser::ide_facts::{self, DeclClass, TopLevelKind, Visibility};
use crate::source::FileId;

/// One public declaration, or a module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub file: PathBuf,
    /// One-based.
    pub line: usize,
    /// `module`, `procedure`, `struct`, `enum`, `alias`, `type` (a `#type`, array or pointer
    /// type alias), `constant`, `variable` or `parameter` (of `#module_parameters`).
    pub kind: &'static str,
    /// Empty for a module.
    pub symbol: String,
    pub documented: bool,
    /// The docs hold a code block that is not marked to be skipped.
    pub example: bool,
    /// The file and line (one-based) of the declaration whose comment holds the docs: the
    /// entry's own, or what an alias without a comment of its own names.
    pub docs_at: (PathBuf, usize),
}

/// Whether `docs` hold a fenced block of Jai code.
fn has_example(docs: &str) -> bool {
    docs.lines().any(|line| {
        let Some(info) = line.trim_start().strip_prefix("```") else {
            return false;
        };
        let info = info.trim();

        info.is_empty() || info.split([',', ' ']).next() == Some("jai")
    })
}

fn kind_of(decl: &crate::ast::Decl) -> Option<&'static str> {
    if ide_facts::alias_path(decl).is_some() {
        return Some("alias");
    }

    match ide_facts::decl_class(decl) {
        DeclClass::Procedure => Some("procedure"),
        DeclClass::Struct => Some("struct"),
        DeclClass::Enum => Some("enum"),
        DeclClass::TypeAlias => Some("type"),
        DeclClass::Constant => Some("constant"),
        DeclClass::Variable => Some("variable"),
        DeclClass::Library => None,
    }
}

/// Whether the file declares a public procedure with no body at the top level (`#foreign`,
/// `#compiler` and the like). An `#intrinsic` procedure is the module's own API, not a mirror of
/// a native one. Private ones are helpers and say nothing about the rest of the file.
fn declares_bodiless_procs(file: &crate::ast::File) -> bool {
    ide_facts::top_level(file).iter().any(|item| {
        item.visibility == Visibility::Export
            && matches!(item.kind, TopLevelKind::Decl(decl)
            if decl.kind == DeclKind::Const
                && matches!(decl.value.get().map(|v| &v.kind),
                    Some(crate::ast::ExprKind::Proc(lit))
                        if !lit.has_body() && !lit.header.flags.intrinsic()))
    })
}

/// Whether `using` with this filter brings `name` into the importing module. A `using,map` or a
/// filter written as an expression is not followed: the names it brings cannot be read from the
/// syntax alone.
fn lets_through(filter: &UsingFilter, name: &str) -> bool {
    let listed = |names: &[crate::ast::Ident]| names.iter().any(|n| n.name.as_str() == name);

    match filter {
        UsingFilter::None | UsingFilter::NoParameters => true,
        UsingFilter::Only(names) => listed(names),
        UsingFilter::Except(names) => !listed(names),
        UsingFilter::Map(_)
        | UsingFilter::Computed {
            ..
        } => false,
    }
}

/// The entries of the module parameters and program parameters `stmt` lists in `file`.
fn parameters(file: &Path, text: &str, stmt: &crate::ast::ModuleParametersStmt) -> Vec<Entry> {
    stmt.params
        .iter()
        .chain(&stmt.runtime_params)
        .filter_map(|p| p.name.as_ref())
        .map(|name| {
            let start = name.span.start as usize;
            let doc = docs::declaration(text, start);
            let line = text[..start].matches('\n').count() + 1;

            Entry {
                file: file.to_path_buf(),
                line,
                kind: "parameter",
                symbol: name.name.as_str().to_owned(),
                documented: doc.is_some(),
                example: doc.as_deref().is_some_and(has_example),
                docs_at: (file.to_path_buf(), line),
            }
        })
        .collect()
}

/// The first words of a file that holds, by hand, names the headers define or the generated declarations need, such as
/// the integer typedefs the generator maps to built-ins: it is part of the binding it sits beside.
const HAND_WRITTEN_BINDING: &str = "// Binding names written by hand";

/// Every public procedure, struct, enum, alias, type alias, constant and variable of the library in `dir`, and the module
/// itself, with whether each has docs and an example. The modules it re-exports with
/// `using Name :: #import "X";` count as its own. Sorted by file and line. Imports are found
/// in the library, then `import_dirs`, then `stdlib`.
pub fn gaps(dir: &Path, stdlib: &Path, import_dirs: &[PathBuf]) -> Vec<Entry> {
    let own = super::own_files(dir, stdlib);
    let module_file = super::canonical(&crate::paths::module_entry(dir));
    let mut files = Files::new(stdlib).with_import_dirs(import_dirs);
    // The filter of a module's own files is `None`; a file brought in by `using X :: #import`
    // carries what that import lets through.
    let mut queue: Vec<(PathBuf, Option<UsingFilter>)> =
        own.into_iter().map(|file| (file, None)).collect();
    let mut seen = BTreeSet::new();
    // Every file of the library and the files they load, parsed once.
    let mut parsed_files = Vec::new();

    while let Some((file, reexport)) = queue.pop() {
        let file = super::canonical(&file);

        if !seen.insert(file.clone()) {
            continue;
        }

        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        let parsed = crate::parser::parse_file_ide(FileId(0), &text);
        let base = file.parent().unwrap_or(Path::new("."));
        let loads: Vec<PathBuf> = ide_facts::top_level(&parsed.file)
            .iter()
            .filter_map(|item| match item.kind {
                TopLevelKind::Load(path, _) => Some(super::canonical(&base.join(path))),
                _ => None,
            })
            .collect();

        queue.extend(loads.iter().map(|load| (load.clone(), reexport.clone())));

        // `using Name :: #import "X";` makes the names of X the module's own to importers: they
        // are part of its API, wherever X keeps them.
        for item in ide_facts::top_level(&parsed.file) {
            let TopLevelKind::Import(import) = item.kind else {
                continue;
            };

            if item.visibility != Visibility::Export || import.name.is_none() {
                continue;
            }

            let Some(filter) = &import.using else {
                continue;
            };
            let Some(found) = files.imported(base, &import.source) else {
                continue;
            };
            let found_dir = found.parent().unwrap_or(Path::new("."));
            let reached = if found.file_name().is_some_and(|n| n == "module.jai") {
                super::own_files(found_dir, stdlib)
            } else {
                vec![found]
            };

            queue.extend(reached.into_iter().map(|f| (f, Some(filter.clone()))));
        }

        parsed_files.push((file, text, parsed, loads, reexport));
    }

    // A file that declares bodiless procedures mirrors a native API or the compiler's
    // built-ins: its types and procedures are documented elsewhere, and are not listed. So are
    // the files it loads (a generated binding's per-platform parts). A file whose first line
    // says it is generated is a binding too: its constants and types mirror the headers.
    let mut bindings: BTreeSet<PathBuf> = parsed_files
        .iter()
        .filter(|(_, text, parsed, ..)| {
            text.starts_with("// Generated")
                || text.starts_with(HAND_WRITTEN_BINDING)
                || declares_bodiless_procs(&parsed.file)
        })
        .map(|(file, ..)| file.clone())
        .collect();
    let mut changed = true;

    while changed {
        changed = false;

        for (file, _, _, loads, _) in &parsed_files {
            if bindings.contains(file) {
                for load in loads {
                    changed |= bindings.insert(load.clone());
                }
            }
        }
    }

    let mut out = Vec::new();

    for (file, text, parsed, _, reexport) in &parsed_files {
        let binding = bindings.contains(file);
        let mut first_statement = None;

        for item in ide_facts::top_level(&parsed.file) {
            first_statement.get_or_insert(item.span.start as usize);

            if let TopLevelKind::ModuleParameters(stmt) = item.kind
                && reexport.is_none()
            {
                out.extend(parameters(file, text, stmt));
            }

            let TopLevelKind::Decl(decl) = item.kind else {
                continue;
            };
            let (Some(kind), Some(first)) = (kind_of(decl), decl.names.first()) else {
                continue;
            };
            let start = item.span.start as usize;

            if binding || item.visibility != Visibility::Export {
                continue;
            }

            // `a, b := 1, 2;` is one statement with one comment: its names share the docs.
            let (site, at) = docs::docs_site(&mut files, file.clone(), first.span.start as usize);
            let site_text = docs::Resolver::text(&mut files, &site);
            let doc = site_text.as_ref().and_then(|t| docs::declaration(t, at));
            let docs_line = site_text.as_ref().map_or(1, |t| {
                t.get(..at)
                    .map_or(1, |before| before.matches('\n').count() + 1)
            });

            for name in &decl.names {
                if !reexport
                    .as_ref()
                    .is_none_or(|f| lets_through(f, name.name.as_str()))
                {
                    continue;
                }

                out.push(Entry {
                    file: file.clone(),
                    line: text[..start].matches('\n').count() + 1,
                    kind,
                    symbol: name.name.as_str().to_owned(),
                    documented: doc.is_some(),
                    example: doc.as_deref().is_some_and(has_example),
                    docs_at: (site.clone(), docs_line),
                });
            }
        }

        if *file == module_file {
            // A comment directly above the first statement documents that, not the module.
            let opening = docs::opening(text).filter(|o| {
                first_statement
                    .and_then(|at| docs::located_above(text, at))
                    .is_none_or(|first| first.line != o.line)
            });

            out.push(Entry {
                file: file.clone(),
                line: 1,
                kind: "module",
                symbol: String::new(),
                documented: opening.is_some(),
                example: opening.as_ref().is_some_and(|o| has_example(&o.text)),
                docs_at: (file.clone(), 1),
            });
        }
    }

    out.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
    out
}

/// The records `jaic -doc_gaps` prints:
/// `file<TAB>line<TAB>kind<TAB>symbol<TAB>doc<TAB>example<TAB>docs file<TAB>docs line`
/// with `doc` and `example` as `1` or `0`, and the last two naming the declaration whose
/// comment holds the docs.
pub fn records(entries: &[Entry]) -> String {
    let mut out = String::new();

    for e in entries {
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            e.file.to_string_lossy().replace(['\t', '\n'], " "),
            e.line,
            e.kind,
            e.symbol,
            u8::from(e.documented),
            u8::from(e.example),
            e.docs_at.0.to_string_lossy().replace(['\t', '\n'], " "),
            e.docs_at.1
        ));
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("jaic-doc-gaps-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        for (file, text) in files {
            let path = dir.join(file);

            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }

        dir
    }

    fn rows(entries: &[Entry]) -> Vec<(&str, &str, bool, bool)> {
        entries
            .iter()
            .map(|e| (e.kind, e.symbol.as_str(), e.documented, e.example))
            .collect()
    }

    #[test]
    fn public_declarations_report_docs_and_examples() {
        let dir = library(
            "public",
            &[
                (
                    "module.jai",
                    "// A module.\n\nImpl :: #import,file \"impl.jai\";\n\n// Has an example.\n//\n// ```jai\n// documented();\n// ```\ndocumented :: () {}\n\nbare :: () {}\n\n// Types.\nPoint :: struct { x: int; }\n\nMode :: enum { A; }\n\nforwarded :: Impl.forwarded;\n\nmissing :: Impl.missing;\n\nCONSTANT :: 3;\n\n#scope_module\n\nhidden :: () {}\n\nHidden_Type :: struct { x: int; }\n\n#scope_file\n\nprivate :: () {}\n",
                ),
                (
                    "impl.jai",
                    "// Docs written at the target.\nforwarded :: () {}\n\nmissing :: () {}\n",
                ),
            ],
        );
        let found = gaps(&dir, Path::new("/nowhere"), &[]);
        let module = rows(&found);

        assert!(module.contains(&("module", "", true, false)), "{module:?}");
        assert!(module.contains(&("procedure", "documented", true, true)));
        assert!(module.contains(&("procedure", "bare", false, false)));
        assert!(module.contains(&("struct", "Point", true, false)));
        assert!(module.contains(&("enum", "Mode", false, false)));
        assert!(module.contains(&("alias", "forwarded", true, false)));
        assert!(module.contains(&("alias", "missing", false, false)));

        assert!(module.contains(&("constant", "CONSTANT", false, false)));

        for hidden in ["hidden", "Hidden_Type", "private"] {
            assert!(module.iter().all(|r| r.1 != hidden), "{hidden} is listed");
        }

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_modules_own_parameters_are_listed_with_their_docs() {
        let dir = library(
            "parameters",
            &[
                (
                    "module.jai",
                    "// A module.\n\n#module_parameters(\n    // Checks more.\n    CHECKS := false,\n    BARE: s32 = 4\n)(\n    // Logs calls.\n    LOG := false\n);\n\nusing Part :: #import \"part\";\n\n#load \"more.jai\";\n",
                ),
                (
                    "more.jai",
                    "#module_parameters(\n    // From a loaded file.\n    LOADED := 1\n);\n",
                ),
                (
                    "modules/part/module.jai",
                    "// Part.\n\n#module_parameters(\n    // Of the part.\n    INNER := 1\n);\n",
                ),
            ],
        );
        let found = gaps(&dir, Path::new("/nowhere"), &[]);
        let parameters: Vec<_> = found
            .iter()
            .filter(|e| e.kind == "parameter")
            .map(|e| (e.symbol.as_str(), e.documented, e.line, e.docs_at.1))
            .collect();

        assert_eq!(
            parameters,
            [
                ("CHECKS", true, 5, 5),
                ("BARE", false, 6, 6),
                ("LOG", true, 9, 9),
                ("LOADED", true, 3, 3)
            ]
        );

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn modules_re_exported_with_using_count_as_the_importing_modules_own() {
        let dir = library(
            "reexport",
            &[
                (
                    "module.jai",
                    "// A module.\n\nusing Part :: #import \"part\";\n\nusing,only(kept) Other :: #import \"other\";\n\nPlain :: #import \"plain\";\n\nusing,except(skipped) Rest :: #import \"rest\";\n",
                ),
                (
                    "modules/part/module.jai",
                    "// Part.\n\n#load \"more.jai\";\n\nbare :: () {}\n\n#scope_file\n\nprivate :: () {}\n",
                ),
                ("modules/part/more.jai", "// Documented.\nmore :: () {}\n"),
                (
                    "modules/other/module.jai",
                    "kept :: () {}\n\ndropped :: () {}\n",
                ),
                ("modules/plain/module.jai", "unseen :: () {}\n"),
                (
                    "modules/rest/module.jai",
                    "shown :: () {}\n\nskipped :: () {}\n",
                ),
            ],
        );
        let found = gaps(&dir, Path::new("/nowhere"), &[]);
        let names: Vec<_> = found.iter().map(|e| (e.kind, e.symbol.as_str())).collect();

        for want in [
            ("procedure", "bare"),
            ("procedure", "more"),
            ("procedure", "kept"),
            ("procedure", "shown"),
        ] {
            assert!(names.contains(&want), "{want:?} is not listed: {names:?}");
        }

        for hidden in ["private", "dropped", "unseen", "skipped"] {
            assert!(names.iter().all(|n| n.1 != hidden), "{hidden} is listed");
        }

        let more = found.iter().find(|e| e.symbol == "more").unwrap();

        assert!(more.documented && more.file.ends_with("modules/part/more.jai"));

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn constants_variables_and_type_aliases_are_listed_with_their_docs() {
        let dir = library(
            "values",
            &[(
                "module.jai",
                "// A module.\n\n// Largest count.\nLIMIT :: 3;\n\nBOUND :: 4;\n\n// Calls so far.\ncounter := 0;\n\nloose: int;\n\nfirst, second := 1, 2;\n\n// A handle.\nHandle :: #type *void;\n\nGrid :: [4] int;\n\nLib :: #library \"native\";\n\n#scope_file\n\nsecret :: 1;\n\nhidden_counter := 0;\n",
            )],
        );
        let found = gaps(&dir, Path::new("/nowhere"), &[]);

        assert_eq!(
            rows(&found),
            [
                ("module", "", true, false),
                ("constant", "LIMIT", true, false),
                ("constant", "BOUND", false, false),
                ("variable", "counter", true, false),
                ("variable", "loose", false, false),
                ("variable", "first", false, false),
                ("variable", "second", false, false),
                ("type", "Handle", true, false),
                ("type", "Grid", false, false),
            ]
        );

        let line = |symbol: &str| found.iter().find(|e| e.symbol == symbol).unwrap().docs_at.1;

        assert_eq!((line("LIMIT"), line("counter"), line("Handle")), (4, 9, 16));

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_alias_without_a_comment_names_the_declaration_that_holds_the_docs() {
        let dir = library(
            "docs-at",
            &[
                (
                    "module.jai",
                    "// A module.\n\nImpl :: #import,file \"impl.jai\";\n\nforwarded :: Impl.forwarded;\n\n// Its own.\nowned :: Impl.owned;\n",
                ),
                (
                    "impl.jai",
                    "\n// Docs written at the target.\nforwarded :: () {}\n\nowned :: () {}\n",
                ),
            ],
        );
        let found = gaps(&dir, Path::new("/nowhere"), &[]);
        let at = |symbol: &str| {
            let entry = found
                .iter()
                .find(|e| e.symbol == symbol && e.file.ends_with("module.jai"))
                .unwrap();

            (
                entry
                    .docs_at
                    .0
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned(),
                entry.docs_at.1,
            )
        };

        assert_eq!(at("forwarded"), ("impl.jai".to_string(), 3));
        assert_eq!(at("owned"), ("module.jai".to_string(), 8));

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_alias_through_an_os_chosen_impl_finds_its_target_in_any_branch() {
        let dir = library(
            "branches",
            &[
                (
                    "module.jai",
                    "// A module.\n\nshared :: Impl.shared;\n\nhost_only :: Impl.host_only;\n\n#if OS == .NONE Impl :: #import,file \"bare.jai\";\nelse Impl :: #import,file \"host.jai\";\n",
                ),
                ("bare.jai", "// Bare shared.\nshared :: () {}\n"),
                (
                    "host.jai",
                    "// Host shared.\nshared :: () {}\n\n// Only on a host.\nhost_only :: () {}\n",
                ),
            ],
        );
        let found = gaps(&dir, Path::new("/nowhere"), &[]);
        let module = rows(&found);

        assert!(
            module.contains(&("alias", "shared", true, false)),
            "{module:?}"
        );
        assert!(
            module.contains(&("alias", "host_only", true, false)),
            "{module:?}"
        );

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_comment_above_the_first_declaration_is_not_the_modules() {
        let dir = library(
            "opening",
            &[("module.jai", "// About the procedure.\nfirst :: () {}\n")],
        );
        let found = gaps(&dir, Path::new("/nowhere"), &[]);

        assert_eq!(
            rows(&found),
            [
                ("module", "", false, false),
                ("procedure", "first", true, false)
            ]
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn private_foreign_helpers_do_not_hide_public_declarations() {
        let dir = library(
            "private-foreign",
            &[(
                "module.jai",
                "// Wraps a helper.\n\nwrapper :: () {}\n\nPoint :: struct { x: int; }\n\n#scope_file\n\nhelper :: (x: int) -> int #foreign lib;\n",
            )],
        );
        let found = gaps(&dir, Path::new("/nowhere"), &[]);

        assert_eq!(
            rows(&found),
            [
                ("module", "", true, false),
                ("procedure", "wrapper", false, false),
                ("struct", "Point", false, false)
            ]
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn files_of_foreign_declarations_are_not_listed() {
        let dir = library(
            "foreign",
            &[
                (
                    "module.jai",
                    "// Binding.\n\n#load \"native.jai\";\nwrapper :: () {}\n",
                ),
                (
                    "native.jai",
                    "native_call :: (x: int) -> int #foreign lib;\nNative_Struct :: struct { x: int; }\n",
                ),
            ],
        );
        let found = gaps(&dir, Path::new("/nowhere"), &[]);

        assert_eq!(
            rows(&found),
            [
                ("module", "", true, false),
                ("procedure", "wrapper", false, false)
            ]
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn files_of_intrinsic_procedures_are_listed() {
        let dir = library(
            "intrinsic",
            &[
                (
                    "module.jai",
                    "// Math.\n\n#load \"intrinsics.jai\";\nwrapper :: () {}\n",
                ),
                (
                    "intrinsics.jai",
                    "// Rounds up.\nceil :: (x: float64) -> float64 #intrinsic;\nPoint :: struct { x: int; }\n",
                ),
            ],
        );
        let found = gaps(&dir, Path::new("/nowhere"), &[]);

        assert_eq!(
            rows(&found),
            [
                ("procedure", "ceil", true, false),
                ("struct", "Point", false, false),
                ("module", "", true, false),
                ("procedure", "wrapper", false, false)
            ]
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_generated_file_is_a_binding_even_without_foreign_procedures() {
        let dir = library(
            "generated",
            &[
                (
                    "module.jai",
                    "// Wrapper.\n\n#load \"declarations.jai\";\nwrapper :: () {}\n",
                ),
                (
                    "declarations.jai",
                    "// Generated by Bindings_Generator.\n\nGL_ONE :: 1;\ncounter := 0;\nPoint :: struct { x: int; }\n",
                ),
            ],
        );
        let found = gaps(&dir, Path::new("/nowhere"), &[]);

        assert_eq!(
            rows(&found),
            [
                ("module", "", true, false),
                ("procedure", "wrapper", false, false)
            ]
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_file_of_hand_written_binding_names_is_a_binding() {
        let dir = library(
            "hand-written-names",
            &[
                (
                    "module.jai",
                    "// Wrapper.\n\n#load \"names.jai\";\n#load \"other.jai\";\nwrapper :: () {}\n",
                ),
                (
                    "names.jai",
                    "// Binding names written by hand beside the generated ones.\n\nDWORD :: u32;\n",
                ),
                (
                    "other.jai",
                    "// Support.\n\nOTHER :: u32;\nhelper :: () {}\n",
                ),
            ],
        );
        let found = gaps(&dir, Path::new("/nowhere"), &[]);
        let names: Vec<&str> = found.iter().map(|e| e.symbol.as_str()).collect();

        assert!(!names.contains(&"DWORD"), "{names:?}");
        assert!(
            names.contains(&"helper") && names.contains(&"OTHER"),
            "{names:?}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn files_a_binding_loads_are_part_of_the_binding() {
        let dir = library(
            "split",
            &[
                ("module.jai", "// Binding.\n\n#load \"native.jai\";\n"),
                (
                    "native.jai",
                    "native_call :: (x: int) -> int #foreign lib;\n#if OS == .LINUX { #load \"native/linux.jai\"; }\n",
                ),
                ("native/linux.jai", "Linux_Struct :: struct { x: int; }\n"),
            ],
        );
        let found = gaps(&dir, Path::new("/nowhere"), &[]);

        assert_eq!(rows(&found), [("module", "", true, false)]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_alias_of_a_module_in_an_import_dir_has_the_docs_of_its_target() {
        let dir = library(
            "import-dir",
            &[
                (
                    "lib/module.jai",
                    "// A module.\n\nShapes :: #import \"Shapes\";\n\nmake :: Shapes.make;\n",
                ),
                ("more/Shapes/module.jai", "// Makes one.\nmake :: () {}\n"),
            ],
        );
        let (lib, more) = (dir.join("lib"), vec![dir.join("more")]);
        let alias = |import_dirs: &[PathBuf]| {
            let found = gaps(&lib, Path::new("/nowhere"), import_dirs);

            rows(&found)
                .into_iter()
                .find(|r| r.1 == "make")
                .map(|r| r.2)
        };

        assert_eq!(alias(&[]), Some(false));
        assert_eq!(alias(&more), Some(true));
        let _ = std::fs::remove_dir_all(dir);
    }
}
