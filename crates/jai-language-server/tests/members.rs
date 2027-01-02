//! References to and renames of struct fields and enum members.
use jai_language_server::Position;
use test_support::TempDir;
use test_support::lsp::server::{Doc, Location, Server, Setup, applied};

const PROGRAM: &str = r"Vec :: struct {
    x: float;
    y: float;
}

Other :: struct {
    x: int;
}

Base :: struct {
    id: int;
}

Player :: struct {
    using base: Base;
    pos: Vec;
}

Kind :: enum {
    ONE;
    TWO;
}

Pick :: enum { ONE; }

main :: () {
    v := Vec.{ x = 1, y = 2 };
    o := Other.{ x = 3 };
    p: Player;
    q := *p;
    p.pos.x = v.x + 1;
    q.id = 4;
    q.base.id += p.id;
    k := Kind.ONE;
    if k == {
        case .TWO; v.y = 0;
        case .ONE; o.x = 0;
    }
    c: Pick = .ONE;
}
";

fn starts(refs: &[Location]) -> Vec<Position> {
    refs.iter().map(|r| r.range.start).collect()
}

/// Where each of `markers` is in `doc`.
fn positions(doc: &Doc, markers: &[&str]) -> Vec<Position> {
    markers.iter().map(|&marker| doc.position(marker)).collect()
}

#[test]
fn field_references_follow_the_struct_not_the_name() {
    let (mut server, main) = Setup::stdlib().open(PROGRAM);
    let refs = server.references(&main, "x: float");

    assert_eq!(
        starts(&refs),
        positions(&main, &["x: float", "x = 1", "x = v.x", "x + 1"]),
        "{refs:?}"
    );
    // From a use; without the declaration.
    let uses = server.uses(&main, "x + 1");

    assert_eq!(uses.len(), 3, "{uses:?}");
    // The other struct's `x`.
    let other = server.references(&main, "x: int");

    assert_eq!(
        starts(&other),
        positions(&main, &["x: int", "x = 3", "x = 0"]),
        "{other:?}"
    );
}

#[test]
fn fields_through_pointers_and_using() {
    let (mut server, main) = Setup::stdlib().open(PROGRAM);
    let refs = server.references(&main, "id: int");

    assert_eq!(
        starts(&refs),
        positions(&main, &["id: int", "id = 4", "id += ", "id;\n    k"]),
        "{refs:?}"
    );
}

#[test]
fn rename_a_field() {
    let (mut server, main) = Setup::stdlib().open(PROGRAM);
    let prepared = server.prepare_rename(&main, "x = 1");

    assert_eq!(prepared, Some(main.range("|x| = 1")));
    let edits = server.rename(&main, "x = 1", "px");

    assert_eq!(edits.len(), 1, "{edits:?}");
    // `Vec`'s `x` only: `Other`'s keeps its name.
    assert_eq!(
        applied(PROGRAM, &edits[main.uri()]),
        PROGRAM
            .replace("x: float", "px: float")
            .replace("x = 1", "px = 1")
            .replace("p.pos.x = v.x", "p.pos.px = v.px")
    );
}

#[test]
fn enum_member_references_and_rename() {
    let (mut server, main) = Setup::stdlib().open(PROGRAM);
    let refs = server.references(&main, "Kind.|ONE");

    assert_eq!(
        starts(&refs),
        positions(&main, &["ONE;\n    TWO", "Kind.|ONE", ".|ONE; o"]),
        "{refs:?}"
    );
    let edits = server.rename(&main, ".|TWO;", "SECOND");

    assert_eq!(edits.len(), 1, "{edits:?}");
    assert_eq!(
        applied(PROGRAM, &edits[main.uri()]),
        PROGRAM.replace("TWO", "SECOND")
    );
    // The other enum's `ONE`.
    let pick = server.references(&main, "ONE; }");

    assert_eq!(
        starts(&pick),
        positions(&main, &["ONE; }", "= .|ONE;"]),
        "{pick:?}"
    );
}

#[test]
fn references_reach_project_files_that_are_not_open() {
    let dir = TempDir::new("jailsp-members");

    std::fs::create_dir_all(&dir).unwrap();
    let util = "Point :: struct { x: int; }\n";
    let main = "#load \"util.jai\";\nmain :: () { p: Point; p.x = 1; }\n";

    std::fs::write(dir.join("util.jai"), util).unwrap();
    std::fs::write(dir.join("main.jai"), main).unwrap();
    std::fs::write(
        dir.join("jacket.toml"),
        "[project]\nentry = [\"main.jai\"]\n",
    )
    .unwrap();
    // No workspace folder: the project is found from the file.
    let mut server = Setup::stdlib().start();
    let util = server.open(dir.join("util.jai").to_str().unwrap(), util);
    let refs = server.references(&util, "x:");

    assert_eq!(refs.len(), 2, "{refs:?}");
    assert!(
        refs.iter().any(|r| r.uri.ends_with("/main.jai")),
        "{refs:?}"
    );
}

#[test]
fn members_of_modules_cannot_be_renamed() {
    let text = "#import \"Basic\";\nmain :: () { a: [..] int; a.count = 0; }\n";
    let (mut server, main) = Setup::stdlib().open(text);

    assert_eq!(server.prepare_rename(&main, "count"), None, "{text}");
}

const GOTO: &str = r#"Color :: enum { RED; GREEN; }

Inner :: struct {
    name: string;
    color: Color;
}

Stuff :: struct {
    stuff_a: int;
    struct {
        anon_b: int;
        anon_c: int;
    }
}

main :: () {
    stuff: Stuff;
    stuff.stuff_a = 1;
    stuff.anon_c = 2;
    items: [2] Inner;
    for m: items {
        print_name(m.name);
    }
    for * p: items {
        p.name = "x";
    }
    c := Color.RED;
}

print_name :: (s: string) {}
"#;

/// Where go to definition at `cursor` leads.
fn definition(server: &mut Server, doc: &Doc, cursor: &str) -> Vec<Position> {
    starts(&server.definition(doc, cursor))
}

#[test]
fn definition_of_struct_members() {
    let (mut server, main) = Setup::stdlib().open(GOTO);

    for (cursor, declaration) in [
        ("stuff_a = 1", "stuff_a: int"),
        // A member of the anonymous struct inside `Stuff`.
        ("anon_c = 2", "anon_c: int"),
        // Through a `for` variable, by value and by pointer.
        ("name);", "name: string"),
        ("name = \"x\"", "name: string"),
    ] {
        assert_eq!(
            definition(&mut server, &main, cursor),
            [main.position(declaration)],
            "{cursor}"
        );
    }

    // References and rename work from those uses too.
    let refs = server.references(&main, "name);");

    assert_eq!(refs.len(), 3, "{refs:?}");
    let refs = server.references(&main, "anon_c = 2");

    assert_eq!(refs.len(), 2, "{refs:?}");
    assert!(
        server.prepare_rename(&main, "anon_c = 2").is_some(),
        "no rename at `anon_c = 2`"
    );
}

#[test]
fn definition_of_enum_members() {
    let (mut server, main) = Setup::stdlib().open(GOTO);

    assert_eq!(
        definition(&mut server, &main, "Color.|RED"),
        [main.position("RED; GREEN")]
    );
    let refs = server.references(&main, "Color.|RED");

    assert_eq!(refs.len(), 2, "{refs:?}");
}
