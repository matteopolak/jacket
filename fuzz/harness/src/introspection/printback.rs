//! Print every declaration the compiler reports back to source with the stdlib's `Program_Print`,
//! and run what comes out: it should print what the program prints. A procedure printed from a
//! message and from `compiler_get_nodes(code_of(...))` should read the same.

use std::collections::BTreeMap;

use super::check::{Differences, listing};
use super::export::{Files, run};

/// A metaprogram that compiles the program under `program/` and prints its global declarations.
const PRINTER: &str = r##"#import "Basic";
#import "Compiler";
#import "Program_Print";
#import "String";

#run {
    w := compiler_create_workspace("printed");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    paths: [..] string;
    array_add(*paths, "program/modules");
    for options.import_path array_add(*paths, it);
    options.import_path = paths;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_file("program/main.jai", w);

    // Printed once everything is typechecked.
    globals: [..] *Code_Declaration;

    while true {
        message := compiler_wait_for_message();

        if !message break;

        if message.kind == {
        case .TYPECHECKED;
            checked := cast(*Message_Typechecked) message;

            for checked.declarations {
                declaration := it.expression;

                if !(declaration.flags & .IS_GLOBAL) continue;
                if declaration.name == "show_code" continue;

                if !declaration.enclosing_load continue;

                // A module procedure nothing uses may have a null body: nothing to print.
                expression := declaration.expression;
                module := contains(declaration.enclosing_load.fully_pathed_filename, "program/modules");
                if module && expression && expression.kind == .PROCEDURE_HEADER {
                    header := cast(*Code_Procedure_Header) expression;
                    if !header.body_or_null continue;
                }

                if contains(declaration.enclosing_load.fully_pathed_filename, "program/") {
                    array_add(*globals, declaration);
                }
            }

        case .COMPLETE;
            break;
        }
    }

    for declaration: globals {
        expression := declaration.expression;

        if expression && expression.kind == .PROCEDURE_HEADER {
            view: String_Builder;
            print_expression(*view, expression);
            print("VIEW message %\n%\nEND\n", declaration.name, builder_to_string(*view));
        }

        builder: String_Builder;

        if print_declaration(*builder, declaration) {
            print("%;\n", builder_to_string(*builder));
        } else {
            print("#assert false \"% cannot be printed\";\n", declaration.name);
        }
    }

    compiler_end_intercept(w);
}

main :: () {}
"##;

/// Added to the program: prints what `code_of` says of the procedures in `names`.
fn code_views(names: &[String]) -> String {
    let calls: String = names
        .iter()
        .map(|name| format!("    show_code(code_of({name}), \"{name}\");\n"))
        .collect();

    format!(
        "#import \"Compiler\";
#import \"Program_Print\";
show_code :: (code: Code, name: string) {{
    view: String_Builder;
    print_expression(*view, compiler_get_nodes(code));
    print(\"VIEW code_of %\\n%\\nEND\\n\", name, builder_to_string(*view));
}}
#run {{
{calls}}}
"
    )
}

/// What each source says of each procedure.
type Views = BTreeMap<(String, String), String>;

/// Take the views out of `printed`, leaving the declarations.
fn split_views(printed: &str) -> (String, Views) {
    let mut source = String::new();
    let mut views = Views::new();
    let mut lines = printed.lines();

    while let Some(line) = lines.next() {
        let Some(header) = line.strip_prefix("VIEW ") else {
            source.push_str(line);
            source.push('\n');
            continue;
        };
        let (from, name) = header.split_once(' ').unwrap_or((header, ""));
        let text: Vec<&str> = lines.by_ref().take_while(|l| *l != "END").collect();
        views.insert((name.to_string(), from.to_string()), text.join("\n"));
    }

    (source, views)
}

/// The declarations of `files` as the printer writes them.
fn print_back(files: &Files, names: &[String]) -> Result<String, String> {
    let mut all: Files = files
        .iter()
        .map(|(name, text)| (format!("program/{name}"), text.clone()))
        .collect();
    all.entry("program/main.jai".into())
        .or_default()
        .push_str(&code_views(names));
    all.insert("main.jai".into(), PRINTER.to_string());

    let printed = run(&all);

    if printed.ok() {
        Ok(printed.stdout)
    } else {
        Err(printed.errors)
    }
}

/// Compare a program that ran and printed `stdout` with its printed form.
pub fn check(files: &Files, names: &[String], stdout: &str, out: &mut Differences) {
    let program = listing(files);
    let printed = match print_back(files, names) {
        Ok(printed) => printed,
        Err(error) => {
            out.add("print_back.failed", || {
                format!("print_back.failed: {error}\n{program}")
            });
            return;
        }
    };
    let (printed, views) = split_views(&printed);

    for name in names {
        let view = |from: &str| views.get(&(name.clone(), from.to_string()));
        let (message, code) = (view("message"), view("code_of"));

        if message != code {
            out.add("views.code_of", || {
                format!(
                    "views.code_of: the procedure `{name}` reads\n{}\nin the message and\n{}\nfrom `code_of`\n{program}",
                    message.map_or("nothing", String::as_str),
                    code.map_or("nothing", String::as_str)
                )
            });
        }
    }

    let again = Files::from([(
        "main.jai".to_string(),
        format!("#import \"Basic\";\n{printed}"),
    )]);
    let ran = run(&again);
    let shown = listing(&again);

    if !ran.ok() {
        out.add("print_back.does not compile or run", || {
            format!(
                "print_back.does not compile or run: {}\n{program}printed as\n{shown}",
                ran.errors
            )
        });
    } else if ran.stdout != stdout {
        out.add("print_back.output", || {
            format!(
                "print_back.output: the program prints {stdout:?}, printed back it prints {:?}\n{program}printed as\n{shown}",
                ran.stdout
            )
        });
    }
}
