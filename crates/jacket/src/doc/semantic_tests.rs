use jaic_cli_args::shared::SharedFlags;

use super::*;

fn checker() -> Checker {
    Checker {
        stdlib: test_support::repo::stdlib(),
        roots: SharedFlags::default(),
    }
}

/// The class of the name at `line`, `character`.
fn at(roles: &[Role], line: u32, character: u32) -> Option<&str> {
    roles
        .iter()
        .find(|r| r.0 == line && r.1 == character)
        .map(|r| r.3.as_str())
}

#[test]
fn names_take_the_class_of_what_they_resolve_to() {
    let program = "\
#import \"Basic\";
Point :: struct { x: int; }
Color :: enum { RED; }
scale :: (p: Point, by: int) -> Point {
    return .{p.x * by};
}
main :: () {
    q := scale(.{2}, 3);
    print(\"%\\n\", q.x, Color.RED);
}
";
    let roles = &checker().roles(&[program.to_owned()])[0];

    // `scale(.{2}, 3)`: a procedure call.
    assert_eq!(at(roles, 7, 9), Some("f"), "{roles:?}");
    // `p: Point`: a type.
    assert_eq!(at(roles, 3, 13), Some("t"), "{roles:?}");
    // `p.x * by`: a parameter and a field.
    assert_eq!(at(roles, 4, 13), Some("v"), "{roles:?}");
    assert_eq!(at(roles, 4, 15), Some("p"), "{roles:?}");
    assert_eq!(at(roles, 4, 19), Some("v"), "{roles:?}");
    // `Color.RED`: a type and an enum member.
    assert_eq!(at(roles, 8, 22), Some("t"), "{roles:?}");
    assert_eq!(at(roles, 8, 28), Some("e"), "{roles:?}");
}

#[test]
fn a_program_with_an_error_keeps_the_names_before_and_after_it() {
    let program = "\
#import \"Basic\";
twice :: (n: int) -> int { return n * 2; }
main :: () {
    a := twice(1);
    b: int = \"not a number\";
    print(\"%\\n\", twice(a));
}
";
    let roles = &checker().roles(&[program.to_owned()])[0];

    assert_eq!(at(roles, 3, 9), Some("f"), "{roles:?}");
    assert_eq!(at(roles, 5, 17), Some("f"), "{roles:?}");
}

#[test]
fn names_of_a_library_jacket_built_are_known() {
    let built = test_support::TempDir::new("doc-names-built");
    let module = built.path().join("Extensions/Bindings/Thing");

    std::fs::create_dir_all(&module).unwrap();
    std::fs::write(module.join("module.jai"), "poke :: () {}\n").unwrap();
    let platform = jaic::target::Target::host().bindings_platform().unwrap();
    let mut checker = checker();

    checker.roots.binding_dirs = vec![(platform, built.path().to_path_buf())];
    let program = "\
#import \"Extensions/Bindings/Thing\";
main :: () {
    poke();
}
";
    let roles = &checker.roles(&[program.to_owned()])[0];

    assert_eq!(at(roles, 2, 4), Some("f"), "{roles:?}");
}

/// A site of one module, `Basic`, whose blocks the checker has read.
fn site_with(programs: Vec<String>) -> super::super::site::Site {
    let mut site = super::super::site::Site::new(
        vec![super::super::model::Module {
            id: "Basic".into(),
            ..Default::default()
        }],
        Vec::new(),
        "/".into(),
        String::new(),
        String::new(),
        String::new(),
        false,
    );
    let roles = checker().roles(&programs);

    site.checked = programs.into_iter().zip(roles).collect();
    site
}

#[test]
fn a_piece_of_a_program_is_checked_as_the_body_of_main() {
    let code = "\
describe :: (b: *String_Builder, n: int) {
    append(b, \"many\");
}
describe(*builder, 3);";
    let checked = Checked::fragment(code);

    assert!(
        checked.text.contains("main :: () {\n    describe :: ("),
        "{}",
        checked.text
    );
    let roles = checker().roles(std::slice::from_ref(&checked.text));
    let shown = checked.shown(&roles[0]);
    let at = |line, character| {
        shown
            .iter()
            .find(|r| (r.0, r.1) == (line, character))
            .map(|r| r.2)
    };

    // A type, a call, a parameter: on the block's own lines and columns.
    assert_eq!(at(0, 17), Some("t"), "{shown:?}");
    assert_eq!(at(1, 4), Some("f"), "{shown:?}");
    assert_eq!(at(1, 11), Some("v"), "{shown:?}");
    assert_eq!(at(3, 0), Some("f"), "{shown:?}");
}

#[test]
fn an_example_that_is_not_run_is_coloured_by_what_its_names_are() {
    let code = "\
pad :: (b: *String_Builder, width: int) {
    for 1..width append(b, \" \");
}
";
    let info = "jai,no_run";
    let module = super::super::model::Module {
        id: "Basic".into(),
        ..Default::default()
    };
    let program = super::super::example::checked_program(info, code, &module).unwrap();
    let site = site_with(vec![program.text]);
    let html = super::super::example::view(
        &site,
        (&site.modules[0], &site.modules[0]),
        ("a.jai", 1),
        (info, code),
        false,
    )
    .code_html;

    assert!(
        html.contains("*<span class=\"t\">String_Builder</span>"),
        "{html}"
    );
    assert!(
        html.contains("<span class=\"f\">append</span>(<span class=\"v\">b</span>"),
        "{html}"
    );
    assert!(html.contains("..<span class=\"v\">width</span>"), "{html}");
}

#[test]
fn a_page_block_that_does_not_compile_is_coloured_up_to_its_error() {
    let code = "\
main :: () {
    total := sum(1, 2);
    total = \"text\";
}
sum :: (a: int, b: int) -> int { return a + b; }";
    let site = site_with(vec![code.to_owned()]);
    let known = site.known(&Checked::whole(code), code).unwrap();
    let html = super::super::highlight::jai(code, &|_| None, Some(&known));

    assert!(
        html.contains("<span class=\"f\">sum</span>(<span class=\"n\">1</span>"),
        "{html}"
    );
    assert!(
        html.contains("<span class=\"v\">a</span> + <span class=\"v\">b</span>"),
        "{html}"
    );
}

#[test]
fn programs_checked_together_name_what_each_names_alone() {
    let module = super::super::model::Module {
        id: "Basic".into(),
        ..Default::default()
    };
    let example = super::super::example::checked_program(
        "jai",
        "b: String_Builder;\nappend(*b, \"x\");\nexpect(builder_string_length(*b) == 1);\n",
        &module,
    )
    .unwrap();
    // Both fragments declare `main` and `Shape`, and one fails to compile.
    let programs = vec![
        example.text,
        Checked::fragment("Shape :: struct { sides: int; }\ns: Shape;\nprint(\"%\\n\", s.sides);")
            .text,
        Checked::fragment("Shape :: enum { ROUND; }\nr := Shape.ROUND;\nr = 7.5;").text,
    ];
    let checker = checker();
    let together = checker.roles(&programs);
    let parses = jaic::parser::SharedParseReuse::default();

    for (text, roles) in programs.iter().zip(&together) {
        assert!(roles.len() > 3, "{text}\n{roles:?}");
        assert_eq!(
            Some(roles),
            on_big_stack(|| checker.alone(text, &parses))
                .flatten()
                .as_ref(),
            "{text}"
        );
    }
}
