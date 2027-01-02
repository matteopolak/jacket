//! Which programs are compiled and merged to count generic instances.

use std::path::Path;

use jai_language_server::TextChange;
use test_support::lsp::{uri_of, virtual_session};

use crate::polymorph_instances::GENERIC;

#[test]
fn closed_workspace_callers_outside_the_library_tree_are_merged_and_cached() {
    let files = [
        (
            "/workspace/jacket.toml",
            "[project]\nentry=[\"a.jai\",\"b.jai\",\"c.jai\",\"d.jai\"]\nimport-path=[\"/shared\"]\n",
        ),
        (
            "/workspace/a.jai",
            "L :: #import \"Lib\"; main :: () { x:u8; L.identity(x); L.identity(x); }",
        ),
        (
            "/workspace/b.jai",
            "L :: #import \"Lib\"; main :: () { x:u16; L.identity(x); }",
        ),
        (
            "/workspace/c.jai",
            "L :: #import \"Lib\"; main :: () { x:u32; L.identity(x); }",
        ),
        (
            "/workspace/d.jai",
            "L :: #import \"Lib\"; main :: () { x:u64; L.identity(x); }",
        ),
        ("/shared/Lib/module.jai", GENERIC),
    ];
    let mut s = virtual_session(&files, &["/shared"], None);

    s.set_workspace_folders(vec!["/workspace".into()]);
    let uri = uri_of(Path::new("/shared/Lib/module.jai"));

    s.open(uri.clone(), 1, GENERIC.into()).unwrap();
    let lenses = s.code_lenses(&uri).unwrap();
    let at = lenses[0].range.start;

    assert_eq!(
        s.polymorphs(&uri, at),
        ["T = u16", "T = u32", "T = u64", "T = u8"]
    );
    assert_eq!(lenses[1].command.title, "no polymorphs yet");
    let before = s.compile_counts();

    assert!(before.0 >= 4);

    for _ in 0..3 {
        assert_eq!(s.polymorphs(&uri, at).len(), 4);
    }

    assert_eq!(
        before,
        s.compile_counts(),
        "summaries must survive compiler eviction"
    );
    let caller = uri_of(Path::new("/workspace/a.jai"));

    s.open(caller.clone(), 1, files[1].1.into()).unwrap();
    s.polymorphs(&uri, at);
    let before = s.compile_counts().0;

    s.change(
        &caller,
        2,
        &[TextChange {
            range: None,
            range_length: None,
            text: "L :: #import \"Lib\"; main :: () { x:s32; L.identity(x); }".into(),
        }],
    )
    .unwrap();
    assert_eq!(
        s.polymorphs(&uri, at),
        ["T = s32", "T = u16", "T = u32", "T = u64"]
    );
    assert_eq!(
        s.compile_counts().0,
        before + 1,
        "only the changed caller program recompiles"
    );
}

#[test]
fn all_child_workspaces_of_a_build_contribute() {
    let lib = GENERIC;
    let build = "#import \"Compiler\"; #run { set_build_options_dc(.{do_output=false}); for 0..1 { w:=compiler_create_workspace(\"child\"); o:=get_build_options(w); o.output_type=.NO_OUTPUT; set_build_options(o,w); add_build_string(\"generated_marker :: 42;\",w); if it==0 add_build_file(\"a.jai\",w); else add_build_file(\"b.jai\",w); } }";
    let a =
        "L :: #import \"Lib\"; main :: () {#assert generated_marker==42; x:u32; L.identity(x);}";
    let b =
        "L :: #import \"Lib\"; main :: () {#assert generated_marker==42; x:u64; L.identity(x);}";
    let dir = test_support::lsp::project(
        "poly-build",
        &[
            ("z-build.jai", build),
            (
                "jacket.toml",
                "[project]\nentry=[\"a.jai\",\"b.jai\",\"z-build.jai\"]",
            ),
            ("a.jai", a),
            ("b.jai", b),
            ("modules/Lib/module.jai", lib),
        ],
    );
    let mut s = jai_language_server::Session::new(
        jai_language_server::Limits::default(),
        test_support::lsp::modules_environment(None),
    );

    s.set_workspace_folders(vec![dir.to_path_buf()]);
    let uri = uri_of(&dir.join("modules/Lib/module.jai"));

    s.open(uri.clone(), 1, lib.into()).unwrap();
    let lenses = s.code_lenses(&uri).unwrap();
    let values = s.polymorphs(&uri, lenses[0].range.start);

    assert_eq!(values, ["T = u32", "T = u64"], "{lenses:?}");
    assert!(
        !lenses[0].command.title.contains("incomplete"),
        "{lenses:?}"
    );
    let before = s.compile_counts();

    assert_eq!(
        before.0, 1,
        "only the build is compiled: the programs it builds are not compiled on their own"
    );
    s.code_lenses(&uri).unwrap();
    assert_eq!(s.compile_counts(), before);
}

#[test]
fn an_edit_recompiles_only_the_programs_that_read_it() {
    let only_a = "helper :: () -> u8 { return 1; }\n";
    let b_lib = "twice :: (x: $T) -> T { return x + x; }\n";
    let files = [
        (
            "/app/jacket.toml",
            "[project]\nentry=[\"a.jai\",\"b.jai\"]\nimport-path=[\"/shared\"]\n",
        ),
        (
            "/app/a.jai",
            "L :: #import \"Lib\"; #load \"only_a.jai\"; main :: () { L.identity(helper()); }",
        ),
        (
            "/app/b.jai",
            "L :: #import \"Lib\"; #load \"b_lib.jai\"; main :: () { x:u16; L.identity(x); twice(x); }",
        ),
        ("/app/only_a.jai", only_a),
        ("/app/b_lib.jai", b_lib),
        ("/shared/Lib/module.jai", GENERIC),
    ];
    let mut s = virtual_session(&files, &["/shared"], None);

    s.set_workspace_folders(vec!["/app".into()]);
    let lib = uri_of(Path::new("/shared/Lib/module.jai"));
    let a_file = uri_of(Path::new("/app/only_a.jai"));
    let b_file = uri_of(Path::new("/app/b_lib.jai"));

    s.open(lib.clone(), 1, GENERIC.into()).unwrap();
    s.open(a_file.clone(), 1, only_a.into()).unwrap();
    s.open(b_file.clone(), 1, b_lib.into()).unwrap();
    let identity = s.code_lenses(&lib).unwrap()[0].range.start;

    assert_eq!(s.polymorphs(&lib, identity), ["T = u16", "T = u8"]);
    let lenses = s.code_lenses(&b_file).unwrap();

    assert_eq!(lenses[0].command.title, "1 polymorph: T = u16");
    let before = s.compile_counts().0;
    let edit = |s: &mut jai_language_server::Session, version, text: &str| {
        s.change(
            &a_file,
            version,
            &[TextChange {
                range: None,
                range_length: None,
                text: text.into(),
            }],
        )
        .unwrap();
    };

    edit(&mut s, 2, "helper :: () -> u32 { return 1; }\n");
    // b.jai never read only_a.jai, and a.jai never read b_lib.jai: nothing compiles, and the
    // answer says a.jai's part is not known yet.
    let lenses = s.code_lenses(&b_file).unwrap();

    assert_eq!(
        s.compile_counts().0,
        before,
        "no program compiles for b_lib.jai"
    );
    assert_eq!(
        lenses[0].command.title,
        "1 polymorph: T = u16 (analysis incomplete)"
    );
    assert!(s.has_background_work());
    // The library is read by both, but only a.jai changed: one compile.
    assert_eq!(s.polymorphs(&lib, identity), ["T = u16", "T = u32"]);
    assert_eq!(s.compile_counts().0, before + 1, "b.jai is not recompiled");
    // Recompiling a.jai for the library answered the work that was waiting.
    assert!(!s.background_work());
    let lenses = s.code_lenses(&b_file).unwrap();

    assert_eq!(lenses[0].command.title, "1 polymorph: T = u16");
    assert_eq!(s.compile_counts().0, before + 1);
    // Left for later, the stale program compiles in the background, once.
    edit(&mut s, 3, "helper :: () -> s8 { return 1; }\n");
    let lenses = s.code_lenses(&b_file).unwrap();

    assert!(lenses[0].command.title.ends_with("(analysis incomplete)"));
    assert!(s.background_work());
    assert!(!s.background_work());
    assert_eq!(s.compile_counts().0, before + 2);
    let lenses = s.code_lenses(&b_file).unwrap();

    assert_eq!(lenses[0].command.title, "1 polymorph: T = u16");
    assert_eq!(s.polymorphs(&lib, identity), ["T = s8", "T = u16"]);
    assert_eq!(s.compile_counts().0, before + 2);
}

#[test]
fn lens_compiles_keep_the_open_programs_analyses() {
    let files = [
        (
            "/app/jacket.toml",
            "[project]\nentry=[\"a.jai\",\"b.jai\",\"c.jai\"]\nimport-path=[\"/shared\"]\n",
        ),
        (
            "/app/a.jai",
            "L :: #import \"Lib\"; main :: () { x:u8; L.identity(x); }",
        ),
        (
            "/app/b.jai",
            "L :: #import \"Lib\"; main :: () { x:u16; L.identity(x); }",
        ),
        (
            "/app/c.jai",
            "L :: #import \"Lib\"; main :: () { x:u32; L.identity(x); }",
        ),
        ("/shared/Lib/module.jai", GENERIC),
    ];
    let mut s = virtual_session(&files, &["/shared"], None);

    s.set_workspace_folders(vec!["/app".into()]);
    let a = uri_of(Path::new("/app/a.jai"));
    let lib = uri_of(Path::new("/shared/Lib/module.jai"));

    s.open(a.clone(), 1, files[1].1.into()).unwrap();
    s.open(lib.clone(), 1, GENERIC.into()).unwrap();
    s.diagnostics(&a).unwrap();
    let at = s.code_lenses(&lib).unwrap()[0].range.start;

    assert_eq!(s.polymorphs(&lib, at), ["T = u16", "T = u32", "T = u8"]);
    let before = s.compile_counts().0;

    s.diagnostics(&a).unwrap();
    assert_eq!(
        s.compile_counts().0,
        before,
        "a.jai's analysis was not evicted"
    );
}
