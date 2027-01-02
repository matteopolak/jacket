//! The parser and compiler on half typed source.

use std::sync::Arc;

#[test]
fn recovered_or_semantically_invalid_bodies_cannot_run_at_compile_time() {
    use std::path::Path;

    use jaic::ide::IdeFacts;
    use jaic::sema::{Compiler, Options, VirtualFs};

    for broken in [
        "bad := (",
        "bad := missing_name;",
        "same :: 1; same :: 2;",
        "push_context,defer_pop unknown;",
    ] {
        let source = format!(
            "Context :: struct {{ state: int; }}\ndamaged :: () -> int {{\n    {broken}\n    healthy := 42;\n    return healthy;\n}}\n#run damaged();\n"
        );

        for editor in [false, true] {
            let mut fs = VirtualFs::default();

            fs.insert("/partial-edits/main.jai", source.as_bytes());
            let mut options = Options::host();

            options.runtime_support = false;
            options.stack_trace = false;
            let mut compiler = Compiler::new(options, Arc::new(fs));

            if editor {
                compiler
                    .ed
                    .record(IdeFacts::new(vec![jaic::ide::IdeRoot::under(
                        "/partial-edits/",
                    )]));
            }

            assert!(
                compiler
                    .compile_program(Path::new("/partial-edits/main.jai"))
                    .is_err(),
                "invalid body executed: {source}"
            );
        }
    }

    let source = "damaged :: () -> int #expand {\n    bad := (\n    return 42;\n}\ncaller :: () -> int { return damaged(); }\n#run caller();\n";
    let mut fs = VirtualFs::default();

    fs.insert("/partial-edits/main.jai", source.as_bytes());
    let mut options = Options::host();

    options.runtime_support = false;
    options.stack_trace = false;
    let mut compiler = Compiler::new(options, Arc::new(fs));

    compiler
        .ed
        .record(IdeFacts::new(vec![jaic::ide::IdeRoot::under(
            "/partial-edits/",
        )]));
    assert!(
        compiler
            .compile_program(Path::new("/partial-edits/main.jai"))
            .is_err(),
        "a recovered macro ran as valid code"
    );
}

#[test]
fn excessive_nesting_recovers_the_next_declaration_without_building_a_deep_tree() {
    // Match the existing core parser depth test and production compiler stack.
    std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(|| {
            let text = format!("damaged :: () {{ {}\nlast :: () {{}}\n", "{".repeat(4000));
            let parsed = jaic::parser::parse_file_ide(jaic::source::FileId(0), &text);

            assert!(
                parsed
                    .diagnostics
                    .iter()
                    .any(|d| d.message.contains("nested too deeply"))
            );
            assert!(parsed.file.stmts.iter().any(
        |s| matches!(&s.kind, jaic::ast::StmtKind::Decl(d) if d.names[0].name.as_str() == "last")
    ));
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn statements_before_the_first_case_are_each_reported_where_they_are() {
    let text = "main :: () {\n    if which == {\n        x := 1;\n        x += 2;\n        case 0;\n            f();\n    }\n    g();\n}\n";
    let parsed = jaic::parser::parse_file_ide(jaic::source::FileId(0), text);
    let errors: Vec<_> = parsed
        .diagnostics
        .iter()
        .map(|d| {
            (
                &text[d.span.start as usize..d.span.end as usize],
                d.message.as_str(),
            )
        })
        .collect();

    assert_eq!(
        errors,
        [
            ("x := 1;", "expected `case` in switch body, found `x`"),
            ("x += 2;", "expected `case` in switch body, found `x`"),
        ]
    );
}

#[test]
fn an_index_inside_a_broken_if_body_keeps_the_body_brace() {
    let text = "main :: () {\n    #if OS == .WINDOWS {\n        if args. == 2 {\n            x := f(args[1]);\n        }\n    } else {\n        y := 1;\n    }\n}\n";
    let parsed = jaic::parser::parse_file_ide(jaic::source::FileId(0), text);
    let errors: Vec<_> = parsed
        .diagnostics
        .iter()
        .map(|d| d.message.as_str())
        .collect();

    assert_eq!(errors, ["expected identifier after `.`, found `==`"]);
}
