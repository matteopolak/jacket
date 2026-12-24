//! Ours: a file that names the type table and is loaded late lists the types of a compile that kept
//! nothing, after edits of the files around it.
use std::path::Path;

use jai_language_server::{Session, TextChange};
use test_support::lsp::{open_from_disk, project, uri_of, workspace_session};

const MAIN: &str = "#import \"Basic\";\n#import \"Hash_Table\";\nyes :: () -> bool { t: Table(string, int); table_add(*t, \"a\", 1); return t.count == 1; }\n#if #run yes() { #load \"late.jai\"; }\nmain :: () { print(\"%\\n\", 1); }\n";

/// Reports the whole table as one warning.
const LATE: &str = "#import \"Compiler\";\n#run {\n    b: String_Builder;\n    for get_type_table() {\n        name := \"\";\n        if it.type == .STRUCT name = (cast(*Type_Info_Struct) it).name;\n        print(*b, \"% % %;\", it.type, it.runtime_size, name);\n    }\n    compiler_report(builder_to_string(*b), mode = .WARNING);\n}\n";

/// The report of the table, among what `session` says about `late.jai`.
fn table(session: &Session, folder: &Path) -> String {
    let said: Vec<String> = session
        .diagnostics(&uri_of(&folder.join("late.jai")))
        .unwrap()
        .into_iter()
        .map(|d| d.message)
        .filter(|m| m.contains("STRUCT"))
        .collect();

    assert_eq!(said.len(), 1, "{said:?}");
    said.concat()
}

/// The change of a whole file to `text`.
fn whole(text: &str) -> [TextChange; 1] {
    [TextChange {
        range: None,
        range_length: None,
        text: text.into(),
    }]
}

#[test]
fn a_late_file_lists_the_types_of_a_fresh_check_after_edits() {
    let folder = project("late-table", &[("main.jai", MAIN), ("late.jai", LATE)]);
    let mut edited = workspace_session(folder.path());
    let (main, _) = open_from_disk(&mut edited, folder.path(), "main.jai");
    let (late, _) = open_from_disk(&mut edited, folder.path(), "late.jai");
    let first = table(&edited, folder.path());

    assert!(first.contains("Table"), "{first}");

    // Another ordinary body, then the late file.
    let new_main = MAIN.replace("print(\"%\\n\", 1);", "p: *[3] s16; print(\"%\\n\", p);");
    let new_late = LATE.replace("name := \"\";", "name := \"none\";");

    edited.change(&main, 2, &whole(&new_main)).unwrap();
    let _ = edited.diagnostics(&main);

    edited.change(&late, 2, &whole(&new_late)).unwrap();

    let after = table(&edited, folder.path());

    std::fs::write(folder.path().join("main.jai"), &new_main).unwrap();
    std::fs::write(folder.path().join("late.jai"), &new_late).unwrap();
    let mut fresh = workspace_session(folder.path());

    open_from_disk(&mut fresh, folder.path(), "main.jai");
    open_from_disk(&mut fresh, folder.path(), "late.jai");
    assert_eq!(after, table(&fresh, folder.path()));
    assert_ne!(after, first);
}
