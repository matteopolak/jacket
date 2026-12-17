//! Compiles a program the way an editor analysis does, then optionally changes it, so a counter
//! run in each mode shows what the change costs:
//! `declaration_paste_bench <kind> <base|edit|full> <stdlib>`. `base` compiles the program,
//! `edit` also makes the change in the finished compile, and `full` compiles the program with the
//! change written in, as a check of the whole program does. The kinds: `paste` adds five
//! procedures between two of the program's own, `struct` adds a member to a struct that 100
//! procedures take, `enum` adds a member to an enum that 100 procedures take, and `poly` changes
//! a polymorphic procedure that 100 procedures call.
use std::sync::Arc;

use jaic::ide::{IdeFacts, IdeRoot};
use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};
use jaic::source::SourcePath;

const PROCEDURES: usize = 300;
const AFTER: usize = 150;
const USERS: usize = 100;

fn program(kind: &str, changed: bool) -> String {
    let mut text = String::from("#import \"Basic\";\n");

    match kind {
        "paste" => {
            for i in 0..PROCEDURES {
                text += &format!("p{i} :: (a: s64) -> s64 {{ return a + {i}; }}\n");

                if changed && i == AFTER {
                    text += &(0..5)
                        .map(|i| format!("q{i} :: (a: s64) -> s64 {{ return p{i}(a) * 2; }}\n"))
                        .collect::<String>();
                }
            }

            text += "main :: () {\n    total := 0;\n";

            for i in (0..PROCEDURES).step_by(10) {
                text += &format!("    total += p{i}(1);\n");
            }

            text += "    print(\"%\\n\", total);\n}\n";
        }
        "struct" => {
            let extra = if changed {
                " z: s64;"
            } else {
                ""
            };

            text += &format!("Point :: struct {{ x: s64; y: s64;{extra} }}\n");

            for i in 0..USERS {
                text += &format!("u{i} :: (p: Point) -> s64 {{ return p.x + p.y + {i}; }}\n");
            }

            text += "main :: () {\n    p: Point;\n    total := 0;\n";

            for i in (0..USERS).step_by(10) {
                text += &format!("    total += u{i}(p);\n");
            }

            text += "    print(\"%\\n\", total);\n}\n";
        }
        "enum" => {
            let extra = if changed {
                " BLUE;"
            } else {
                ""
            };

            text += &format!("Color :: enum {{ RED; GREEN;{extra} }}\n");

            for i in 0..USERS {
                text += &format!(
                    "u{i} :: (c: Color) -> s64 {{ if c == .RED return {i}; return 0; }}\n"
                );
            }

            text += "main :: () {\n    total := 0;\n";

            for i in (0..USERS).step_by(10) {
                text += &format!("    total += u{i}(.GREEN);\n");
            }

            text += "    print(\"%\\n\", total);\n}\n";
        }
        "poly" => {
            let op = if changed {
                "*"
            } else {
                "+"
            };

            text += &format!("twice :: (x: $T) -> T {{ return x {op} x; }}\n");

            for i in 0..USERS {
                text += &format!("u{i} :: () -> s64 {{ return twice({i}); }}\n");
            }

            text += "main :: () {\n    total := 0;\n";

            for i in (0..USERS).step_by(10) {
                text += &format!("    total += u{i}();\n");
            }

            text += "    print(\"%\\n\", total);\n}\n";
        }
        other => panic!("no kind {other}"),
    }

    text
}

fn main() {
    let mut args = std::env::args().skip(1);
    let kind = args.next().expect("a kind: paste, struct, enum or poly");
    let mode = args.next().expect("a mode: base, edit or full");
    let stdlib = std::path::PathBuf::from(args.next().expect("the stdlib directory"));
    let dir = std::env::temp_dir().join(format!("declaration-edit-bench-{}", std::process::id()));

    std::fs::create_dir_all(&dir).unwrap();

    let entry = dir.join("program.jai");
    let text = program(&kind, mode == "full");

    std::fs::write(&entry, &text).unwrap();

    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);

    let mut compiler = Compiler::new(options, Arc::new(NativeFs));

    compiler
        .ed
        .record(IdeFacts::new(vec![IdeRoot::under(&dir)]));
    compiler
        .begin_sources(&[ProgramSource::File(entry.clone())])
        .and_then(|()| compiler.finish_program())
        .expect("the program compiles");
    let _ = compiler.ide_check_all();

    if mode == "edit" {
        let file = compiler
            .src
            .files
            .iter()
            .find(|f| matches!(&f.path, SourcePath::File(p) if p.ends_with("program.jai")))
            .unwrap()
            .id;
        let old = program(&kind, false);
        let new: Arc<str> = program(&kind, true).into();
        let edited = if kind == "paste" {
            let line = format!("p{AFTER} :: (a: s64) -> s64 {{ return a + {AFTER}; }}\n");
            let at = (old.find(&line).unwrap() + line.len()) as u32;
            let (removed, hull) = compiler
                .ide_declarations_touching(file, at, at)
                .expect("a declaration to take");
            let growth = new.len() - old.len();

            compiler.ide_replace_declarations(
                &removed,
                hull,
                &new,
                hull.start as usize..hull.end as usize + growth,
            )
        } else {
            let marker = match kind.as_str() {
                "struct" => "Point :: ",
                "enum" => "Color :: ",
                _ => "twice :: ",
            };
            let at = old.find(marker).unwrap();
            let span = jaic::source::Span {
                file,
                start: at as u32,
                end: (at + old[at..].find('\n').unwrap()) as u32,
            };
            let end = at + new[at..].find('\n').unwrap();

            compiler.ide_replace_declaration(span, &new, at..end)
        };
        let edited = edited.expect("the change is made in place");

        eprintln!(
            "checked again: {} bodies, {} declarations made again, {} errors",
            edited.bodies.len(),
            edited.redeclared,
            edited.errors.len()
        );
    }

    std::fs::remove_dir_all(&dir).ok();
}
