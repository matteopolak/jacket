//! An index made for one name answers as the index of the whole library, from fewer files.
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::{StdlibIndex, StdlibView, Wanted, import_names, imported_modules};
use crate::fxhash::HashMap;
use crate::sema::{FileSystem, NativeFs};
use crate::shared::Lock;

/// The real file system, counting the reads of each file.
#[derive(Default)]
struct Counting(Lock<HashMap<PathBuf, usize>>);

impl FileSystem for Counting {
    fn read(&self, path: &Path) -> Option<Vec<u8>> {
        *self.0.borrow_mut().entry(path.to_path_buf()).or_insert(0) += 1;
        NativeFs.read(path)
    }

    fn is_file(&self, path: &Path) -> bool {
        NativeFs.is_file(path)
    }

    fn is_dir(&self, path: &Path) -> bool {
        NativeFs.is_dir(path)
    }

    fn list_dir(&self, path: &Path) -> Vec<(String, bool)> {
        NativeFs.list_dir(path)
    }
}

/// The modules `view` gives for `wanted`, each with how many modules import it.
fn answer(view: &StdlibView, wanted: Wanted<'_>) -> Vec<(String, u32)> {
    let modules = match wanted {
        Wanted::Name(name) => view.modules_exporting_name(name, &NativeFs),
        Wanted::Operator(op) => view.modules_exporting_operator(op, &[], &[]),
        Wanted::Everything => unreachable!("not a question"),
    };
    // One module needs no order, so what imports it is not worked out.
    let ordered = modules.len() > 1;
    let mut found: Vec<(String, u32)> = modules
        .into_iter()
        .map(|m| {
            let name = view.module_name(m).to_string();
            let importers = view.importers.get(&name).copied().unwrap_or(0);

            (
                name,
                if ordered {
                    importers
                } else {
                    0
                },
            )
        })
        .collect();

    found.sort();
    found
}

/// The library the index tests read. Miri takes minutes over the standard library, so under it
/// they read one of three small modules that share names and operators.
fn library() -> PathBuf {
    if !cfg!(miri) {
        return crate::paths::default_stdlib_dir();
    }

    let root = std::env::temp_dir().join(format!(
        "jaic-index-library-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let files = [
        (
            "A/module.jai",
            "V :: struct {}\nVector3 :: struct {}\nprint :: () {}\nsin :: () {}\nfork :: () {}\n\
             operator + :: (a: V, b: V) -> V { return a; }\n",
        ),
        (
            "B/module.jai",
            "#import \"A\";\nW :: struct {}\nprint :: () {}\nsin :: () {}\n\
             operator + :: (a: W, b: W) -> W { return a; }\n\
             operator [] :: (a: W, i: int) -> int { return i; }\n",
        ),
        (
            "C.jai",
            "#import \"B\";\nHash_Map :: struct {}\nprint :: () {}\n",
        ),
    ];

    for (name, text) in files {
        let path = root.join(name);

        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    root
}

#[test]
fn a_search_for_a_name_answers_as_the_whole_index() {
    let stdlib = library();
    let preload = crate::paths::module_entry(&stdlib.join("Preload"));
    let view = |wanted| {
        StdlibView::new(
            Arc::new(StdlibIndex::build(&NativeFs, &stdlib, wanted)),
            Some(&preload),
            &NativeFs,
        )
    };
    let whole = view(Wanted::Everything);
    let questions = [
        Wanted::Name("print"),
        Wanted::Name("Vector3"),
        Wanted::Name("sin"),
        Wanted::Name("Hash_Map"),
        Wanted::Name("fork"),
        Wanted::Name("prnt"),
        Wanted::Operator("+"),
        Wanted::Operator("[]"),
        Wanted::Operator("<=>"),
    ];
    let mut several = 0;

    for wanted in questions {
        let searched = view(wanted);
        let expected = answer(&whole, wanted);
        let label = match wanted {
            Wanted::Name(text) | Wanted::Operator(text) => text,
            Wanted::Everything => "everything",
        };

        several += usize::from(expected.len() > 1);
        assert_eq!(answer(&searched, wanted), expected, "{label}");
        assert_eq!(
            searched.has_module(label),
            whole.has_module(label),
            "{label}"
        );
    }

    assert!(several > 2, "the order of the answers is compared");
}

#[test]
fn a_name_nothing_declares_reads_each_file_once_and_keeps_none() {
    let fs = Counting::default();
    let stdlib = library();
    let index = StdlibIndex::search(&fs, &stdlib, Wanted::Name("no_library_file_has_this_word"));

    assert!(index.files.is_empty());
    assert!(index.modules.iter().all(|m| m.imports.is_empty()));

    let reads = fs.0.into_inner();
    let modules = |path: &Path| {
        path.strip_prefix(&stdlib)
            .is_ok_and(|p| p.starts_with("internal"))
    };

    assert!(
        reads.len()
            > if cfg!(miri) {
                2
            } else {
                100
            }
    );

    // A private module's files are read for each module that re-exports it.
    for (path, count) in reads {
        assert!(count == 1 || modules(&path), "{}: {count}", path.display());
    }
}

#[test]
fn the_names_an_import_can_have_include_those_it_has() {
    let plain = "#import \"Basic\";\nM :: #import,dir \"parts\"(A = 1);\n// #import \"Math\"";

    assert_eq!(
        import_names(plain),
        Some(vec!["Basic".into(), "parts".into(), "Math".into()])
    );
    assert_eq!(imported_modules(plain), ["Basic"]);
    // Anything else is lexed to find out.
    assert_eq!(import_names("#import /* why */ \"Basic\";"), None);
    assert_eq!(import_names("#import \"a\\\"b\";"), None);
}
