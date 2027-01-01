//! Print every declaration the compiler reports back to source with the stdlib's `Program_Print`,
//! and run what comes out: it should print what the program prints.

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
                if !declaration.enclosing_load continue;

                if contains(declaration.enclosing_load.fully_pathed_filename, "program/") {
                    array_add(*globals, declaration);
                }
            }

        case .COMPLETE;
            break;
        }
    }

    for declaration: globals {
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

/// The declarations of `files` as the printer writes them.
fn print_back(files: &Files) -> Result<String, String> {
    let mut all: Files = files
        .iter()
        .map(|(name, text)| (format!("program/{name}"), text.clone()))
        .collect();
    all.insert("main.jai".into(), PRINTER.to_string());

    let printed = run(&all);

    if printed.ok() {
        Ok(printed.stdout)
    } else {
        Err(printed.errors)
    }
}

/// Compare a program that ran and printed `stdout` with its printed form.
pub fn check(files: &Files, stdout: &str, out: &mut Differences) {
    let program = listing(files);
    let printed = match print_back(files) {
        Ok(printed) => printed,
        Err(error) => {
            out.add("print_back.failed", || {
                format!("print_back.failed: {error}\n{program}")
            });
            return;
        }
    };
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
