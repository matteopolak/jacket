//! A file several entries load is answered from every program that includes it: a declaration
//! the first entry's compile skips (`#if` on a constant that entry sets) is still known where
//! another entry's compile checks it.
use test_support::lsp::server::{Expect::*, Setup};

const LIB: &str = "#if MODE == 1 {\n    only_first :: () -> int { return 1; }\n} else {\n    \
    only_second :: () -> int { return 2; }\n}\n";

const FILES: &[(&str, &str)] = &[
    ("jacket.toml", "[project]\nentry = [\"a.jai\", \"b.jai\"]\n"),
    (
        "a.jai",
        "MODE :: 1;\n#load \"lib.jai\";\nmain :: () { only_first(); }\n",
    ),
    (
        "b.jai",
        "MODE :: 2;\n#load \"lib.jai\";\nmain :: () { only_second(); }\n",
    ),
    ("lib.jai", LIB),
];

/// The hover on `name` in `lib.jai` answers with what an entry's compile knows of it.
#[track_caller]
fn check(name: &str) {
    let mut server = Setup::stdlib().project(FILES).start();
    let lib = server.open_disk("lib.jai");

    server
        .hover(&lib, name)
        .check(&[Has("-> int"), Lacks("Source syntax declaration")]);
}

#[test]
fn a_declaration_the_first_entry_skips_is_answered_from_the_entry_that_checks_it() {
    check("only_second");
}

#[test]
fn the_first_entrys_own_declaration_is_still_answered() {
    check("only_first");
}
