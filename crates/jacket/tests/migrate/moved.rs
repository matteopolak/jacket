//! The migrations for modules that moved.
use super::{migrate, migrated, scratch, text};

/// `old` migrates to `new`, which then compiles and is left alone.
fn assert_moves(name: &str, old: &str, new: &str) {
    let (after, shown) = migrated(name, old);

    assert_eq!(after, new, "{shown}");
    assert!(!shown.contains("no migration covers"), "{shown}");
    let (again, shown) = migrated(&format!("{name}-again"), new);

    assert_eq!(again, new, "second run changed the code: {shown}");
    assert!(shown.contains("nothing to migrate"), "{shown}");
}

/// A program that imports `module` and uses it in `body`.
fn importing(module: &str, body: &str) -> String {
    format!("#import \"Basic\";\n#import \"{module}\";\nmain :: () {{\n{body}}}\n")
}

#[test]
fn a_module_with_the_same_names_gets_its_new_import() {
    let cases = [
        (
            "environment",
            "Extensions/Environment",
            "Extensions/System",
            "    value := environment_variable(\"HOME\");\n    print(\"%\\n\", value);\n",
        ),
        (
            "utf8",
            "Extensions/Utf8",
            "Extensions/Text",
            "    print(\"%\\n\", is_valid(\"a\"));\n",
        ),
        (
            "byte-search",
            "Extensions/Byte_Search",
            "Extensions/Text",
            "    print(\"%\\n\", find(\"abc\", #char \"b\"));\n",
        ),
        (
            "audio-stream",
            "Extensions/Audio_Stream",
            "Extensions/Audio",
            "    reader: Reader;\n    close(*reader);\n",
        ),
        (
            "simple-package",
            "Extensions/Simple_Package",
            "Extensions/Archive",
            "    p := free_package;\n    print(\"%\\n\", p != null);\n",
        ),
        (
            "build-settings",
            "Extensions/Build_Settings",
            "Extensions/Build_Profile",
            "    print(\"%\\n\", build_settings().backend);\n",
        ),
    ];

    for (name, from, to, body) in cases {
        assert_moves(
            &format!("migrate-{name}"),
            &importing(from, body),
            &importing(to, body),
        );
    }
}

#[test]
fn renamed_declarations_of_a_moved_module_follow_it() {
    let cases = [
        (
            "unicode",
            "Extensions/Unicode_Text",
            "Extensions/Unicode",
            "    o: Unicode_Text_Options;\n    e: Unicode_Text_Error;\n    k: Unicode_Text_Error_Kind;\n    print(\"% % %\\n\", o, e, k);\n",
            "    o: Unicode_Options;\n    e: Unicode_Error;\n    k: Unicode_Error_Kind;\n    print(\"% % %\\n\", o, e, k);\n",
        ),
        (
            "frame-arena",
            "Extensions/Frame_Arena",
            "Extensions/Allocators",
            "    a: Frame_Arena;\n    init(*a, 64);\n    fini(*a);\n",
            "    a: Frame_Arena;\n    init(*a, 64);\n    free(*a);\n",
        ),
        (
            "stack-allocator",
            "Extensions/Stack_Allocator",
            "Extensions/Allocators",
            "    s: Stack_Allocator;\n    init(*s, 64);\n    release(*s, allocate(*s, 8));\n    fini(*s);\n",
            "    s: Stack_Allocator;\n    init(*s, 64);\n    free(*s, allocate(*s, 8));\n    free(*s);\n",
        ),
        (
            "tlsf",
            "Extensions/Tlsf",
            "Extensions/Allocators",
            "    t: Tlsf;\n    init(*t, 65536);\n    release(*t, allocate(*t, 8));\n    fini(*t);\n",
            "    t: Tlsf;\n    init(*t, 65536);\n    free(*t, allocate(*t, 8));\n    free(*t);\n",
        ),
        (
            "mimalloc",
            "Extensions/Mimalloc",
            "Extensions/Allocators",
            "    #if OS != .WINDOWS {\n        heap := make_heap();\n        release_heap(heap);\n    }\n",
            "    #if OS != .WINDOWS {\n        heap := make_heap();\n        free(heap);\n    }\n",
        ),
        (
            "crc",
            "Crc",
            "Extensions/Digest",
            "    print(\"%\\n\", crc64(\"a\"));\n",
            "    print(\"%\\n\", checksum(.CRC64, \"a\"));\n",
        ),
    ];

    for (name, from, to, old, new) in cases {
        assert_moves(
            &format!("migrate-{name}"),
            &importing(from, old),
            &importing(to, new),
        );
    }
}

#[test]
fn every_form_of_import_of_a_moved_module_keeps_its_form() {
    let old = r#"#import "Basic";
A :: #import "Extensions/Frame_Arena";
using B :: #import "Crc";
#if OS != .WASM {
    #import "Extensions/Utf8";
}
fini :: (x: int) {}
main :: () {
    a: A.Frame_Arena;
    A.init(*a, 64);
    A.fini(*a);
    fini(1);
    print("% % %\n", crc64("a"), B.crc64("b"), is_valid("c"));
}
"#;
    let new = r#"#import "Basic";
A :: #import "Extensions/Allocators";
using B :: #import "Extensions/Digest";
#if OS != .WASM {
    #import "Extensions/Text";
}
fini :: (x: int) {}
main :: () {
    a: A.Frame_Arena;
    A.init(*a, 64);
    A.free(*a);
    fini(1);
    print("% % %\n", checksum(.CRC64, "a"), B.checksum(.CRC64, "b"), is_valid("c"));
}
"#;

    assert_moves("migrate-import-forms", old, new);
}

#[test]
fn a_declaration_that_left_a_module_imports_the_one_that_has_it() {
    let cases = [
        (
            "free-package",
            "#import \"Basic\";\n#import \"Extensions/Assets\";\nmain :: () {\n    p := free_package;\n    print(\"%\\n\", p != null);\n}\n",
            "#import \"Basic\";\n#import \"Extensions/Assets\";\n#import \"Extensions/Archive\";\nmain :: () {\n    p := free_package;\n    print(\"%\\n\", p != null);\n}\n",
        ),
        (
            "free-package-alias",
            "#import \"Basic\";\nE :: #import \"Extensions/Assets\";\nmain :: () {\n    p := E.free_package;\n    print(\"% %\\n\", p != null, E.asset_path_is_relative(\"a\"));\n}\n",
            "#import \"Basic\";\nE :: #import \"Extensions/Assets\";\n#import \"Extensions/Archive\";\nmain :: () {\n    p := free_package;\n    print(\"% %\\n\", p != null, E.asset_path_is_relative(\"a\"));\n}\n",
        ),
    ];

    for (name, old, new) in cases {
        assert_moves(&format!("migrate-{name}"), old, new);
    }
}

#[test]
fn a_module_of_the_projects_own_is_left_alone() {
    let dir = scratch("migrate-own-module");
    let main =
        "#import \"Basic\";\n#import \"Crc\";\nmain :: () { print(\"%\\n\", crc64(\"a\")); }\n";

    std::fs::create_dir_all(dir.join("vendor/Crc")).unwrap();
    std::fs::write(
        dir.join("jacket.toml"),
        "[project]\nentry = [\"main.jai\"]\nimport-path = [\"vendor\"]\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("vendor/Crc/module.jai"),
        "crc64 :: (s: string) -> u64 { return 1; }\n",
    )
    .unwrap();
    std::fs::write(dir.join("main.jai"), main).unwrap();
    let out = migrate(&dir, &["--apply", "--allow-no-vcs"]);

    assert!(out.status.success(), "{}", text(&out));
    assert_eq!(
        std::fs::read_to_string(dir.join("main.jai")).unwrap(),
        main,
        "{}",
        text(&out)
    );
}

#[test]
fn a_library_jacket_builds_is_imported_from_bindings_and_named_to_sync() {
    for library in ["SDL3", "Raylib"] {
        let old = importing(&format!("Extensions/{library}"), "");
        let (after, shown) = migrated(&format!("migrate-{library}"), &old);

        assert_eq!(
            after,
            importing(&format!("Extensions/Bindings/{library}"), "")
        );
        assert!(
            shown.contains(&format!("jacket builds {library}: run `jacket dep sync`")),
            "{shown}"
        );
    }
}

#[test]
fn the_table_names_modules_that_are_gone_and_modules_that_exist() {
    let stdlib = jaic::default_stdlib_dir();
    let exists = |name: &str| {
        stdlib.join(name).join("module.jai").is_file()
            || stdlib.join(format!("{name}.jai")).is_file()
    };

    for row in jaic::moved_modules::MOVED_MODULES {
        assert!(!exists(row.from), "{} still exists", row.from);

        // A library jacket builds is in the standard library of no checkout.
        match row.to.strip_prefix("Extensions/Bindings/") {
            Some(library) => {
                let recipe = stdlib
                    .join("../tools/bindings/recipes")
                    .join(format!("{}.toml", library.to_ascii_lowercase()));

                assert!(recipe.is_file(), "no recipe builds {}", row.to);
            }
            None => assert!(exists(row.to), "{} does not exist", row.to),
        }
    }
}

#[test]
fn a_using_with_a_list_keeps_its_list_and_renames() {
    for modifier in ["using,except(crc64_later)", "using,only(crc64)"] {
        let program = |import: &str, call: &str| {
            format!(
                "#import \"Basic\";\n{modifier} C :: #import \"{import}\";\nmain :: () {{ print(\"%\\n\", {call}); }}\n"
            )
        };
        let (old, new) = (
            program("Crc", "crc64(\"a\")"),
            program("Extensions/Digest", "checksum(.CRC64, \"a\")"),
        );
        // The list names the renamed declaration too.
        let new = new.replace("only(crc64)", "only(checksum)");
        let (after, shown) = migrated("migrate-using-list", &old);

        assert_eq!(after, new, "{shown}");
    }
}

#[test]
fn an_import_of_crc_that_calls_nothing_only_changes_the_import() {
    assert_moves(
        "migrate-crc-unused",
        &importing("Crc", ""),
        &importing("Extensions/Digest", ""),
    );
}

#[cfg(unix)]
#[test]
fn a_pty_program_follows_to_the_child_api_of_terminal() {
    let program = |import: &str, session: &str, verb: &str| {
        format!(
            r#"#import "Basic";
#import "{import}";

run :: (child: *{session}) -> int {{
    buffer: [256] u8;
    total := 0;
    while true {{
        n := read_{verb}(child, buffer);
        if n < 0 break;
        total += n;
        if n == 0 sleep_milliseconds(2);
    }}
    return total;
}}

main :: () {{
    child, ok := open_{verb}("/bin/sh", "read line; printf done", 80, 24);
    assert(ok);
    defer close_{verb}(*child);
    resize_{verb}(*child, 100, 30);
    written := 0;
    written += write_{verb}(*child, "go\n");
    assert(written == 3 && run(*child) > 0);
    while !poll_exit(*child) sleep_milliseconds(2);
    print("done\n");
}}
"#
        )
    };

    assert_moves(
        "migrate-pty",
        &program("Extensions/Pty", "Session", "session"),
        &program("Extensions/Terminal", "Child", "child"),
    );
}
