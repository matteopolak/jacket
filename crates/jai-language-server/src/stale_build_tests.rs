//! A file stays in the program a build metaprogram made while the metaprogram has not run again
//! after an edit.
use std::path::Path;
use std::sync::Arc;

use super::*;
use crate::TextChange;
use crate::semantic::{BuildFacts, Reads, text_hash};

const FIRST: &str = "#import \"Compiler\";\n#run build();\nbuild :: () {\n    w := compiler_create_workspace(\"app\");\n    \
    add_build_file(\"src/main.jai\", w);\n    add_build_string(\"LIMIT :: 3;\", w);\n}\n";

const MAIN: &str = "#load \"util.jai\";\nmain :: () { x := clamp_it(9); }\n";

const UTIL: &str =
    "clamp_it :: (x: int) -> int {\n    if x > LIMIT return LIMIT;\n    return x;\n}\n";

fn write(dir: &Path, name: &str, text: &str) {
    let path = dir.join(name);

    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// The programs the workspace checks, relative to `dir`.
fn programs(s: &Session, dir: &Path) -> Vec<String> {
    s.programs()
        .unwrap()
        .into_iter()
        .map(|(path, _)| path.strip_prefix(dir).unwrap().display().to_string())
        .collect()
}

#[test]
fn an_edit_leaves_the_files_a_build_made_in_its_program() {
    let dir = std::env::temp_dir().join(format!("jailsp-stale-build-{}", std::process::id()));

    write(&dir, "first.jai", FIRST);
    write(&dir, "src/main.jai", MAIN);
    write(&dir, "src/util.jai", UTIL);

    let dir = jaic::paths::canonicalize(&dir).unwrap();
    let mut s = Session::new(
        Limits::default(),
        Environment {
            services: None,
            fs: Arc::new(jaic::sema::NativeFs),
            options: Arc::new(|_| jaic::sema::Options::host()),
        },
    );
    let util =
        DocumentUri::parse(&format!("file://{}", dir.join("src/util.jai").display())).unwrap();

    s.set_workspace_folders(vec![dir.clone()]);
    s.open(util.clone(), 1, UTIL.into()).unwrap();

    // What a run of `first.jai` recorded: the program it built has `src/main.jai` and `util.jai`.
    let facts = BuildFacts {
        sources: [
            ("first.jai", FIRST),
            ("src/main.jai", MAIN),
            ("src/util.jai", UTIL),
        ]
        .into_iter()
        .map(|(name, text)| (dir.join(name), text_hash(text.as_bytes())))
        .collect(),
        dependencies: Reads::listing(&dir),
        checked: 1,
        complete: true,
        ..BuildFacts::default()
    };

    s.index
        .borrow_mut()
        .record_builds([(dir.join("first.jai"), facts)].into());
    assert_eq!(programs(&s, &dir), ["first.jai"]);

    // An edit to a file the build read: until the build runs again, `src/main.jai` is still part
    // of the program `first.jai` builds, not a program of its own compiled without the code
    // `first.jai` adds.
    s.change(
        &util,
        2,
        &[TextChange {
            range: None,
            range_length: None,
            text: UTIL.replace("return x;", "return x + 0;"),
        }],
    )
    .unwrap();
    assert_eq!(programs(&s, &dir), ["first.jai"]);
    std::fs::remove_dir_all(&dir).ok();
}
