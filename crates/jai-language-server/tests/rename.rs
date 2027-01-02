//! Rename and prepare-rename: which names can be renamed and which uses the edits reach.
//!
//! Cases that differ only in the program, the name under the cursor and the number of edits are
//! rows of [`EDIT_COUNTS`]; those that check where the edits land are rows of [`EDIT_LINES`].
//! The rest need more than one step and stay as tests of their own.
use test_support::lsp::server::{Edit, Expect::Is, Setup, applied};

/// The text edits of renaming what is at `cursor` to `to`, all of them in `program`.
fn rename(program: &str, cursor: &str, to: &str) -> Vec<Edit> {
    let (mut server, main) = Setup::stdlib().open(program);
    let mut documents = server.rename(&main, cursor, to);
    let edits = documents.remove(main.uri()).unwrap_or_default();

    assert!(
        !edits.is_empty() && documents.is_empty(),
        "{cursor} -> {to}: {edits:?}, elsewhere {documents:?}\n{program}"
    );
    edits
}

/// Program, text the cursor is placed at, the new name, how many places are edited.
const EDIT_COUNTS: &[(&str, &str, &str, usize)] = &[
    // A member named in the `only` or `except` list of an enum's `using` is renamed with its
    // declaration, as the list names it.
    (
        "Scancode :: enum u32 {\n    A;\n    B;\n    C;\n}\n\nNarrow :: enum {\n    using,only(B, C) Scancode;\n    Z;\n}\n",
        "C;",
        "N",
        2,
    ),
    (
        "Scancode :: enum u32 {\n    A;\n    B;\n    C;\n}\n\nWide :: enum {\n    using,except(B, C) Scancode;\n    Z;\n}\n",
        "B;",
        "N",
        2,
    ),
    // A register an `#asm` block declares is renamed where the block reads it.
    (
        "main :: () {\n    array: [16] s32;\n    ap := array.data;\n    value: float = 127.53;\n    vp := *value;\n\n    #asm AVX512F {\n        cvtps2dq v1:, [vp]!;\n        movdqu [ap], v1;\n    }\n}\n",
        "v1:",
        "r",
        2,
    ),
    // A member named in `offset_of`, by string or as `Type.member`, is renamed with its field,
    // through a nested path too.
    (
        "Inner :: struct {\n    x: s32;\n}\n\nS :: struct {\n    a: s32;\n    b: Inner;\n}\n\nmain :: () {\n    p := offset_of(S, \"b\");\n    q := offset_of(S.b);\n    r := offset_of(S, \"b.x\");\n}\n",
        "b: Inner",
        "n",
        4,
    ),
    (
        "Inner :: struct {\n    x: s32;\n}\n\nS :: struct {\n    a: s32;\n    b: Inner;\n}\n\nmain :: () {\n    r := offset_of(S, \"b.x\");\n}\n",
        "x: s32",
        "n",
        2,
    ),
    // A local named only inside `type_of` in a constant context is a use of it.
    (
        "main :: () {\n    b := 2.5;\n    #assert type_of(b) == float64;\n    #assert type_of(b) != float32;\n}\n",
        "b :=",
        "n",
        3,
    ),
    // A parameter of a polymorphic struct is renamed where the body uses it.
    (STRUCT_PARAMS, "H: int", "N", 2),
    (STRUCT_PARAMS, "W: int", "N", 2),
    (STRUCT_PARAMS, "T: Type", "N", 2),
    // A parameter of a polymorphic procedure reaches the uses in its body.
    (
        "twice :: (x: $T) -> type_of(x) {\n    return x + x;\n}\n\nmain :: () {\n    y := twice(21);\n}\n",
        "x: $T",
        "n",
        4,
    ),
    // A parameter typed with a bare polymorphic struct is renamed in the body.
    (
        "Base :: struct ($Reading: bool) {\n    depth: int;\n}\n\ndepth_of :: (r: Base) -> int {\n    return r.depth;\n}\n\nmain :: () {\n    w: Base(true);\n    x := depth_of(w);\n}\n",
        "r: Base",
        "n",
        2,
    ),
    // A bare polymorphic struct behind a pointer in an operator's parameter is a use of it.
    (
        "Bucket :: struct(T: Type) {\n    items: [4] T;\n}\n\noperator *[] :: (b: *Bucket, i: int) -> *b.T {\n    return *b.items[i];\n}\n\nmain :: () {\n    b: Bucket(int);\n    b[2] = 5;\n}\n",
        "Bucket ::",
        "Pile",
        3,
    ),
    (
        "Bucket :: struct(T: Type) {\n    items: [4] T;\n}\n\nfirst :: (b: *Bucket) -> int {\n    return b.items[0];\n}\n\nmain :: () {\n    b: Bucket(int);\n    x := first(*b);\n}\n",
        "Bucket ::",
        "Pile",
        3,
    ),
    // Renames take any name the lexer reads as one identifier, non-ASCII characters included.
    (UNICODE, "größe :=", "→size", 2),
    (UNICODE, "größe :=", "ß", 2),
    (UNICODE, "größe :=", "size·2", 2),
    // The names of a `#place` or `#overlay` anchor are uses: a field of the struct, a member
    // reached through it, and a member promoted from a `using` field.
    (ANCHORS, "base: Header;\n    #overlay", "b", 2),
    (ANCHORS, "base: Header;\n    #place", "b", 2),
    (ANCHORS, "table: *u8", "t", 3),
    (ANCHORS, "tag: u32", "t", 2),
    // A call through a procedure value names the parameters of the procedure the value comes
    // from, or of the type it is declared with: the named argument is a use of that parameter.
    (PROC_VALUES, "rest: ..int) -> int {", "more", 4),
    (PROC_VALUES, "rest: ..int) -> int =", "more", 2),
    // `return name = value` names a result of the header, in a procedure and in a macro.
    (NAMED_RETURNS, "first: int", "one", 2),
    (NAMED_RETURNS, "low: int", "least", 2),
    // A polymorph variable a `#modify` block reads, of a procedure and of a struct.
    (
        "f :: (x: $K) -> K\n#modify {\n    return K == int;\n}\n{\n    y: K = x;\n    return y;\n}\n\nmain :: () {\n    f(1);\n}\n",
        "K)",
        "E",
        4,
    ),
    (
        "S :: struct ($K: Type)\n#modify { return K == int; }\n{\n    v: K;\n}\n\nmain :: () {\n    a: S(int);\n}\n",
        "K:",
        "E",
        3,
    ),
    // A local whose name another procedure writes in a branch nothing checks.
    (
        "main :: () {\n    value := 1;\n    value += 2;\n}\n\nother :: () {\n    #if false {\n        value := 3;\n    }\n}\n",
        "value := 1",
        "n",
        2,
    ),
    // An enum member is renamed where a `using` of its enum lets a program write it bare: in a
    // struct, in a procedure, at file scope, and through a filter that keeps its name.
    (
        "Door :: struct {\n    State :: enum {\n        OPEN;\n        SHUT;\n    }\n\n    using State;\n    state := SHUT;\n}\n",
        "SHUT;\n    }",
        "N",
        2,
    ),
    (
        "main :: () {\n    State :: enum {\n        OPEN;\n        SHUT;\n    }\n\n    using State;\n    state := SHUT;\n}\n",
        "SHUT;\n    }",
        "N",
        2,
    ),
    (
        "State :: enum {\n    OPEN;\n    SHUT;\n}\n\nusing State;\n\nmain :: () {\n    state := SHUT;\n}\n",
        "SHUT;\n}\n\nusing",
        "N",
        2,
    ),
    (
        "State :: enum {\n    OPEN;\n    SHUT;\n}\n\nmain :: () {\n    using,except(OPEN) State;\n    state := SHUT;\n}\n",
        "SHUT;\n}\n\nmain",
        "N",
        2,
    ),
    // A member of an enum without a name is renamed where the struct around it uses it, in an
    // instance of a polymorphic struct too.
    (
        "Row :: struct {\n    enum {\n        WIDTH :: 3;\n    }\n\n    cells: [WIDTH] u8;\n}\n\nmain :: () {\n    row: Row;\n}\n",
        "WIDTH ::",
        "N",
        2,
    ),
    (
        "Grid :: struct(COLUMNS: int) {\n    enum {\n        WIDTH :: COLUMNS;\n    }\n\n    cells: [WIDTH] u8;\n}\n\nmain :: () {\n    grid: Grid(3);\n}\n",
        "WIDTH ::",
        "N",
        2,
    ),
    // So is a field read bare through a filter on the variable's `using`.
    (
        "Point :: struct {\n    x: int;\n    y: int;\n}\n\nmain :: () {\n    using,except(x) p: Point;\n    y = 1;\n}\n",
        "y: int",
        "n",
        2,
    ),
];

const NAMED_RETURNS: &str = "two :: () -> first: int, second: int {\n    return second = 2, first = 1;\n}\n\nboth :: () -> low: int, high: int #expand {\n    return high = 2, low = 1;\n}\n\nmain :: () {\n    a, b := two();\n    c, d := both();\n}\n";

const PROC_VALUES: &str = "sum :: (base: int, rest: ..int) -> int {\n    for rest base += it;\n    return base;\n}\n\nmain :: () {\n    s := sum;\n    a := s(base = 5, rest = 7, 8);\n    c := sum(1, rest = 2, 3);\n    p: (base: int, rest: ..int) -> int = sum;\n    b := p(rest = 1, base = 2);\n}\n";

const ANCHORS: &str = "Header :: struct {\n    tag: u32;\n    table: *u8;\n}\n\nObject :: struct {\n    pad: u64;\n    using base: Header;\n    #overlay(base.table) typed: *u32;\n}\n\nPlaced :: struct {\n    pad: u64;\n    base: Header;\n    #place base.table;\n    other: *u32;\n}\n\nPromoted :: struct {\n    using header: Header;\n    #overlay(tag) small: u32;\n}\n";

const STRUCT_PARAMS: &str = "Grid :: struct (T: Type, W: int, H: int) {\n    cells: [H][W] T;\n}\n\nmain :: () {\n    g: Grid(float32, 2, 3);\n}\n";

const UNICODE: &str = "main :: () {\n    größe := 1;\n    größe += 2;\n}\n";

#[test]
fn edits_reach_every_use() {
    for (program, needle, to, count) in EDIT_COUNTS {
        let edits = rename(program, needle, to);

        assert_eq!(
            edits.len(),
            *count,
            "{needle} -> {to}: {edits:?}\n{program}"
        );
    }
}

const MODIFY: &str = r#"positive :: ($n: int) -> int #modify {
    return n > 0, "n must be positive";
} {
    return n;
}

twice :: ($$k: int) -> int #modify {
    return k < 100, "too large";
} {
    return k * 2;
}

main :: () {
    positive(3);
    twice(4);
}
"#;

const OVERLOADS: &str = r#"G :: struct { n: int; }
pick :: (it: $T) -> string { return "poly"; }
pick :: (g: G) -> string { return "G"; }
pick :: (x: s64) -> string { return "s64"; }

main :: () {
    g: G;
    a := pick(g);
    i: s64 = 3;
    b := pick(i);
    c := pick(2.5);
}
"#;

const STRUCT_CONSTANTS: &str = r"Map :: struct {
    LIMIT :: 70;
}

Box :: struct {
    m: Map;
}

main :: () {
    a := Map.LIMIT;
    b := Box.m.LIMIT;
    m: Map;
    c := m.LIMIT;
}
";

const ANONYMOUS: &str = r"using _ :: struct {
    LIMIT :: 70;
}

main :: () {
    a := LIMIT;
    b := LIMIT + 1;
}
";

const BAKED: &str = r"Grid :: struct (T: Type, W: int) {
    cells: [W] T;
}

first :: (g: Grid($T, $W)) -> T {
    sum: T;
    return sum;
}

first_f :: #bake_constants first(T = float32);

main :: () {
    small: Grid(float32, 2);
    x := first_f(small);
}
";

/// Program, text the cursor is placed at, the new name, the line of each edit in the order the
/// server returns them.
const EDIT_LINES: &[(&str, &str, &str, &[u32])] = &[
    // A parameter is renamed in the `#modify` block that reads it, as in the body.
    (MODIFY, "n: int", "m", &[0, 1, 3]),
    (MODIFY, "k: int", "m", &[6, 7, 9]),
    // Renaming one overload renames the whole set: every declaration and every call.
    (OVERLOADS, "pick :: (g", "CAP", &[1, 2, 3, 7, 9, 10]),
    // A constant declared in a struct is found through the type, a field's type or an instance.
    (STRUCT_CONSTANTS, "LIMIT ::", "CAP", &[1, 9, 10, 12]),
    (ANONYMOUS, "LIMIT ::", "CAP", &[1, 5, 6]),
    // `$T`, `-> T`, `sum: T` and `T = float32`, not the struct's own `T`.
    (BAKED, "$|T", "E", &[4, 4, 5, 9]),
];

/// Program, text the cursor is placed at, the name, and the first line that writes it where
/// nothing is checked.
const UNCHECKED_MENTIONS: &[(&str, &str, &str, u32)] = &[
    (
        "helper :: () {}\n\n#if false {\n    g :: () { helper(); }\n}\n\nmain :: () { helper(); }\n",
        "helper ::",
        "helper",
        4,
    ),
    (
        "main :: () {\n    value := 1;\n    value += 2;\n    #if false {\n        value += 3;\n        value += 4;\n    }\n}\n",
        "value :=",
        "value",
        5,
    ),
];

#[test]
fn a_name_written_in_an_unchecked_branch_is_not_renamed() {
    for (program, needle, name, line) in UNCHECKED_MENTIONS {
        let (mut server, main) = Setup::stdlib().open(program);
        let refused = server.try_rename(&main, *needle, "renamed").unwrap_err();
        let (place, rest) = refused
            .split_once(", in an `#if` branch")
            .unwrap_or_else(|| panic!("{refused}"));

        assert!(
            place.starts_with(&format!("`{name}` is also written at ")),
            "{refused}"
        );
        assert!(place.ends_with(&format!(".jai:{line}")), "{refused}");
        assert_eq!(
            rest,
            " this build does not check, which a rename would miss"
        );
    }
}

#[test]
fn edits_land_on_the_right_lines() {
    for (program, needle, to, expected) in EDIT_LINES {
        let lines: Vec<u32> = rename(program, needle, to)
            .iter()
            .map(|e| e.range.start.line)
            .collect();

        assert_eq!(lines, *expected, "{needle} -> {to}\n{program}");
    }
}

#[test]
fn a_constant_of_an_anonymous_using_struct_has_hover_on_its_uses() {
    let (mut server, main) = Setup::stdlib().open(ANONYMOUS);

    for cursor in ["LIMIT;", "LIMIT +"] {
        server.hover(&main, cursor).check(&[Is("LIMIT : s64 : 70")]);
    }
}

#[test]
fn names_that_are_not_one_identifier_are_refused() {
    let (mut server, main) = Setup::stdlib().open(UNICODE);

    for name in ["2size", "a b", "a-b", "if"] {
        let answer = server.try_rename(&main, "größe :=", name);

        assert!(answer.is_err(), "{name}: {answer:?}\n{UNICODE}");
    }
}

const LOOPS: &str = r"main :: () {
    xs: [3] int;
    for xs print(it);
    for o: xs print(o);
}

print :: (n: int) {}
";

/// A loop's implicit `it` has no declaration to rewrite, and a named loop variable is declared
/// where it is written, not at the first matching letters of the loop.
#[test]
fn only_a_written_loop_variable_can_be_renamed() {
    let (mut server, main) = Setup::stdlib().open(LOOPS);

    assert_eq!(server.prepare_rename(&main, "(|it)"), None, "{LOOPS}");

    let documents = server.rename(&main, "o: xs", "n");
    let starts: Vec<_> = documents[main.uri()]
        .iter()
        .map(|e| e.range.start)
        .collect();

    assert_eq!(
        starts,
        [main.position("o: xs"), main.position("(|o)")],
        "{LOOPS}"
    );
}

const OUTSIDE: &str = r#"#import "Basic";

Point :: struct {
    x: int;
}

main :: () {
    p: Point;
    p.x = 3;
    print("%\n", p.x);
}
"#;

/// A name the project does not declare (a built-in type, a procedure of an imported module)
/// cannot be renamed: the edit would break every use, or rewrite a module the project does not own.
#[test]
fn only_names_the_project_declares_can_be_renamed() {
    let (mut server, main) = Setup::stdlib().open(OUTSIDE);

    for cursor in ["x: i|nt;", "p|rint(", "B|asic"] {
        assert_eq!(
            server.prepare_rename(&main, cursor),
            None,
            "{cursor} can be renamed\n{OUTSIDE}"
        );
        assert_eq!(
            server.try_rename(&main, cursor, "other"),
            Ok(serde_json::Value::Null),
            "{cursor}\n{OUTSIDE}"
        );
    }

    // The project's own declarations still can.
    for cursor in ["P|oint;", "p|: Point", "x|: int"] {
        assert!(
            server.prepare_rename(&main, cursor).is_some(),
            "{cursor}\n{OUTSIDE}"
        );
    }
}

#[test]
fn a_parameter_bound_to_a_built_in_type_does_not_make_it_renamable() {
    // `T` is declared at `Box(s64)`'s instance with the value `s64`.
    let source = "Box :: struct (T: Type) {\n    v: s64;\n}\n\nmain :: () {\n    b: Box(s64);\n}\n";
    let (mut server, main) = Setup::stdlib().open(source);

    assert_eq!(server.prepare_rename(&main, "s|64;"), None, "{source}");
}

#[test]
fn renaming_a_global_reaches_the_using_line_that_borrows_its_members() {
    // `using gpu;` names the global; the members it lends (`count`) stay as they are.
    let source = "Data :: struct {\n    count: s64;\n}\n\ngpu: *Data;\nusing gpu;\n\nmain :: () {\n    d: Data;\n    gpu = *d;\n    count = 4;\n}\n";
    let edits = rename(source, "gpu: *Data", "device");
    let mut lines: Vec<u32> = edits.iter().map(|e| e.range.start.line).collect();

    lines.sort_unstable();
    assert_eq!(lines, [4, 5, 9], "{edits:?}\n{source}");
}

/// A member added to the context renames, and the new name renames again. A program that never
/// asks for the context left the member without a declaration to rename, and whether it asked
/// depended on what the process's caches held (found by the `lsp_workspace` fuzzer).
#[test]
fn a_context_member_renames_and_renames_back() {
    let program = "Backend_State :: struct {\n    frames: int;\n}\n\n#add_context backend_state: *Backend_State;\n";
    let (mut server, mut main) = Setup::stdlib().open(program);

    assert!(
        server.prepare_rename(&main, "backend_state").is_some(),
        "{program}"
    );
    let edits = server.rename(&main, "backend_state", "renamed")[main.uri()].clone();

    server.apply(&mut main, &edits);

    assert!(
        server.prepare_rename(&main, "renamed").is_some(),
        "the renamed member cannot be renamed again\n{}",
        main.text()
    );
}

/// A polymorphic procedure renamed and the edits applied as one new text answers as a session
/// that opened the new text does (found by the `lsp_workspace` fuzzer,
/// `fuzz/regressions/lsp_workspace/rename-bare-poly-struct-parameter`).
#[test]
fn a_polymorphic_procedure_renamed_in_place_answers_like_a_fresh_session() {
    std::thread::Builder::new()
        .stack_size(1 << 28)
        .spawn(|| {
            let before = std::fs::read_to_string(test_support::repo::path(
                "fuzz/regressions/lsp_workspace/rename-bare-poly-struct-parameter",
            ))
            .unwrap();
            let (mut server, mut main) = Setup::stdlib().open(&before);
            let _ = server.diagnostics(&main);
            let edits = server.rename(&main, "step :: (r", "fzrn_0")[main.uri()].clone();
            let after = applied(&before, &edits);

            server.replace(&mut main, &after);

            let (mut fresh, doc) = Setup::stdlib().open(&after);

            assert_eq!(
                server.diagnostics(&main),
                fresh.diagnostics(&doc),
                "{after}"
            );
        })
        .unwrap()
        .join()
        .unwrap();
}
