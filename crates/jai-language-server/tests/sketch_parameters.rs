//! What the sketch of a polymorph nothing instantiates answers, and what it does not run.
use test_support::lsp::project;
use test_support::lsp::server::{Expect::*, Setup};

/// `open` instantiates `Box` with its own `$T` while it is sketched; the `T` in `Box`'s body
/// still names `Box`'s parameter.
#[test]
fn a_struct_parameter_is_its_own_even_when_another_sketch_instantiates_it() {
    let program = "Box :: struct ($T: Type) { v: T; }
open :: (box: Box($T)) -> T { return box.v; }
main :: () {}
";
    let (mut server, main) = Setup::stdlib().open(program);
    let field = server.definition(&main, "T; }");

    assert_eq!(field.len(), 1, "{field:?}");
    assert_eq!(field[0].range.start.line, 0, "{field:?}");
    let result = server.definition(&main, "-> |T {");

    assert_eq!(result.len(), 1, "{result:?}");
    assert_eq!(result[0].range.start, main.position("T)) ->"), "{result:?}");
}

/// A polymorph sketched with `*Box($T)` makes an instance of `Box` that nothing lays out, which
/// must not stop `Box` being sketched: its fields would have no types.
#[test]
fn a_field_of_a_struct_only_pointed_at_has_its_type() {
    let program = "Box :: struct ($T: Type) { count: int; }
Flagged :: struct ($flag: bool) { size: int; }
open :: (box: *Box($T)) {}
close :: (flagged: Flagged($flag)) {}
main :: () {}
";
    let (mut server, main) = Setup::stdlib().open(program);

    for field in ["count", "size"] {
        server
            .hover(&main, field)
            .check(&[Is(&format!("{field}: int"))]);
    }
}

/// Opens a macro `arm` nothing expands, whose body holds `body`, and says whether the program
/// `body` starts as `{start}` ran. Hover and completion after `body` must still answer.
fn sketch_starts_a_program(name: &str, body: &str) -> bool {
    let dir = project(name, &[]);
    let marker = dir.join("started").display().to_string().replace('\\', "/");
    let start = if cfg!(windows) {
        format!("run_command(\"cmd\", \"/c\", \"echo x>> {marker}\")")
    } else {
        format!("run_command(\"/bin/sh\", \"-c\", \"echo x >> '{marker}'\")")
    };
    let (shell, flag) = if cfg!(windows) {
        ("cmd", "/c")
    } else {
        ("/bin/sh", "-c")
    };
    // The top-level run is the program's own: it lets the sketch reach `run_command` too.
    let program = format!(
        "#import \"Basic\";\n#import \"Process\";\n#import \"Compiler\";\n\
         arm :: (code: Code) #expand {{\n    before := 1;\n    {}\n    after := before + 1;\n    \
         print(\"%\", after);\n}}\n#run run_command(\"{shell}\", \"{flag}\", \"exit 0\");\nmain :: () {{}}\n",
        body.replace("{start}", &start)
    );
    let path = dir.join("main.jai");
    let mut server = Setup::stdlib().start();

    std::fs::write(&path, &program).unwrap();
    let main = server.open(path.to_str().unwrap(), &program);

    server.hover(&main, "after)").check(&[Is("after: s64")]);
    server.completion(&main, "after)").check(&["before"], &[]);
    dir.join("started").exists()
}

/// A sketch has no value for a parameter, so compile-time code that reads one does not run.
#[test]
fn a_sketch_runs_no_compile_time_code_on_its_parameters() {
    for (name, body) in [
        (
            "sketch-insert-string",
            "#insert -> string {{ {start}; print(\"%\", code); return \"\"; }}",
        ),
        (
            "sketch-insert-code",
            "#insert -> Code {{ {start}; root := compiler_get_nodes(code); return code; }}",
        ),
        (
            "sketch-insert-local",
            "kept :: code;\n    #insert -> string {{ {start}; print(\"%\", kept); return \"\"; }}",
        ),
    ] {
        let body = body.replace("{{", "{").replace("}}", "}");

        assert!(!sketch_starts_a_program(name, &body), "{body}");
    }
}

/// A constant of the body made from a parameter is made up with it, whatever the order.
#[test]
fn a_sketch_runs_no_compile_time_code_on_a_constant_made_from_a_parameter() {
    assert!(!sketch_starts_a_program(
        "sketch-insert-derived",
        "#insert -> string { {start}; print(\"%\", second); return \"\"; }\n    \
         second :: first;\n    first :: code;",
    ));
    assert!(!sketch_starts_a_program(
        "sketch-insert-local-procedure",
        "local :: () -> Code { return code; }\n    \
         #insert -> string { {start}; print(\"%\", local()); return \"\"; }",
    ));
}

/// A constant table and locals of the compile-time code's own are not stand-ins.
#[test]
fn a_sketch_starts_no_program_from_a_constant_table() {
    assert!(!sketch_starts_a_program(
        "sketch-insert-table",
        "TABLE :: string.[\"a\", \"b\"];\n    \
         #insert -> string { {start}; n := 0; for name: TABLE n += name.count; return \"\"; }",
    ));
}

/// No build runs the compile-time code of a macro nothing expands, so opening one starts
/// nothing, whatever the code reads.
#[test]
fn a_sketch_starts_no_program() {
    assert!(!sketch_starts_a_program(
        "sketch-insert-independent",
        "#insert -> string { {start}; return \"\"; }",
    ));
}

/// Code generated from globals alone is inserted, so what it declares is offered.
#[test]
fn a_sketch_inserts_code_generated_from_globals() {
    let program = "#import \"Compiler\";
TEXT :: \"made := 2;\";
generated :: () -> string { return TEXT; }
arm :: (code: Code) #expand {
    #insert #run generated();
    used := made;
}
main :: () {}
";
    let (mut server, main) = Setup::stdlib().open(program);

    server.completion(&main, "made;").check(&["made"], &[]);
    server.hover(&main, "used").check(&[Is("used: s64")]);
}

/// What a sketch did not run is run, and its value seen, once something expands the macro.
#[test]
fn expanding_a_sketched_macro_runs_its_compile_time_code() {
    let dir = project("sketch-then-expanded", &[]);
    let marker = dir.join("started").display().to_string().replace('\\', "/");
    let (shell, flag, command) = if cfg!(windows) {
        ("cmd", "/c", format!("echo x>> {marker}"))
    } else {
        ("/bin/sh", "-c", format!("echo x >> '{marker}'"))
    };
    let unused = format!(
        "#import \"Basic\";\n#import \"Process\";\n\
         started :: () -> string {{\n    \
         result := run_command(\"{shell}\", \"{flag}\", \"{command}\");\n    \
         if result.type == .EXITED  return \"yes := 1;\";\n    return \"no := 1;\";\n}}\n\
         arm :: () #expand {{\n    #insert #run started();\n}}\nmain :: () {{\n}}\n"
    );
    let used = unused.replace("main :: () {\n", "main :: () {\n    arm();\n");
    let mut server = Setup::stdlib().start();
    let mut main = server.open(dir.join("main.jai").to_str().unwrap(), &unused);

    let _ = server.try_hover(&main, "arm ::");

    assert!(!dir.join("started").exists());
    server.replace(&mut main, &used);
    let hover = server.hover(&main, "#run");

    assert!(dir.join("started").exists());
    hover.check(&[Has("yes := 1;")]);
}
