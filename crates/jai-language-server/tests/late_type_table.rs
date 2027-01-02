//! Ours: a file that names the type table and is loaded late lists the types of a compile that kept
//! nothing, after edits of the files around it.
use test_support::lsp::project;
use test_support::lsp::server::{Doc, Server, Setup};

const MAIN: &str = "#import \"Basic\";\n#import \"Hash_Table\";\nyes :: () -> bool { t: Table(string, int); table_add(*t, \"a\", 1); return t.count == 1; }\n#if #run yes() { #load \"late.jai\"; }\nmain :: () { print(\"%\\n\", 1); }\n";

/// Reports the whole table as one warning.
const LATE: &str = "#import \"Compiler\";\n#run {\n    b: String_Builder;\n    for get_type_table() {\n        name := \"\";\n        if it.type == .STRUCT name = (cast(*Type_Info_Struct) it).name;\n        print(*b, \"% % %;\", it.type, it.runtime_size, name);\n    }\n    compiler_report(builder_to_string(*b), mode = .WARNING);\n}\n";

/// The report of the table, among what `server` says about `late.jai`.
fn table(server: &mut Server, late: &Doc) -> String {
    let said: Vec<String> = server
        .diagnostics(late)
        .into_iter()
        // Not the hints published at the places a note points to.
        .filter(|d| d.severity != 4)
        .map(|d| d.message)
        .filter(|m| m.contains("STRUCT"))
        .collect();

    assert_eq!(said.len(), 1, "{said:?}");
    said.concat()
}

#[test]
fn a_late_file_lists_the_types_of_a_fresh_check_after_edits() {
    let folder = project("late-table", &[("main.jai", MAIN), ("late.jai", LATE)]);
    let mut edited = Setup::stdlib().workspace_at(folder.path()).start();
    let mut main = edited.open_disk("main.jai");
    let mut late = edited.open_disk("late.jai");
    let first = table(&mut edited, &late);

    assert!(first.contains("Table"), "{first}");

    // Another ordinary body, then the late file.
    let new_main = MAIN.replace("print(\"%\\n\", 1);", "p: *[3] s16; print(\"%\\n\", p);");
    let new_late = LATE.replace("name := \"\";", "name := \"none\";");

    edited.replace(&mut main, &new_main);
    let _ = edited.diagnostics(&main);

    edited.replace(&mut late, &new_late);

    let after = table(&mut edited, &late);

    std::fs::write(folder.path().join("main.jai"), &new_main).unwrap();
    std::fs::write(folder.path().join("late.jai"), &new_late).unwrap();
    let mut fresh = Setup::stdlib().workspace_at(folder.path()).start();
    let _main = fresh.open_disk("main.jai");
    let late = fresh.open_disk("late.jai");

    assert_eq!(after, table(&mut fresh, &late));
    assert_ne!(after, first);
}
