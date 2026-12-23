//! One scripted editor session for `tools/bench/scaling.py`, which counts the instructions it executes at
//! several program sizes and fails when they grow faster than the program does.
//!
//! `cargo run --release -p jai-language-server --example lsp_scaling -- SCENARIO DIR FILE LINE [--stdlib DIR]`
//!
//! DIR is opened as a workspace folder and FILE (under it) as the one open document. SCENARIO is:
//!
//! - `edit`: diagnostics, then four edits (insert a statement before 1-based LINE, remove it, again) each
//!   followed by diagnostics, hover, definition and completion at LINE;
//! - `navigate`: hover and go to definition on the name after `+= ` of every line starting with `    total +=`,
//!   so the number of requests grows with the program;
//! - `completion`: ten completions of a name typed at LINE, each after an edit.
use std::path::PathBuf;
use std::sync::Arc;

use jai_language_server::{DocumentUri, Environment, Limits, Position, Range, Session, TextChange};

fn environment(stdlib: PathBuf) -> Environment {
    Environment {
        services: None,
        fs: Arc::new(jaic::sema::NativeFs),
        options: Arc::new(move |_| {
            let mut options = jaic::sema::Options::host();

            options.import_paths = vec![stdlib.clone()];
            options.set_stdlib(&jaic::sema::NativeFs, &stdlib);
            options
        }),
    }
}

/// Insert `text` before `line`, or remove `line` when `text` is empty.
fn edit(line: u32, text: &str) -> TextChange {
    let at = Position {
        line,
        character: 0,
    };
    let end = if text.is_empty() {
        Position {
            line: line + 1,
            character: 0,
        }
    } else {
        at
    };

    TextChange {
        range: Some(Range {
            start: at,
            end,
        }),
        range_length: None,
        text: text.to_string(),
    }
}

fn main() {
    let mut stdlib = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../stdlib");
    let mut rest = Vec::new();
    let mut args = std::env::args().skip(1);

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--stdlib" => stdlib = PathBuf::from(args.next().expect("--stdlib DIR")),
            _ => rest.push(arg),
        }
    }

    let [scenario, dir, file, line] = rest.as_slice() else {
        panic!("usage: lsp_scaling SCENARIO DIR FILE LINE [--stdlib DIR]");
    };
    let dir = jaic::paths::canonicalize_or_absolute(dir).expect("a directory");
    let file = jaic::paths::canonicalize_or_absolute(file).expect("a file");
    let line: u32 = line.parse::<u32>().expect("a line number") - 1;
    let text = std::fs::read_to_string(&file).expect("a readable file");
    let uri = DocumentUri::parse(&format!("file://{}", file.display())).expect("a file URI");
    let mut session = Session::new(Limits::default(), environment(stdlib));

    session.set_workspace_folders(vec![dir]);
    session.open(uri.clone(), 1, text.clone()).expect("open");
    session.diagnostics(&uri).expect("diagnostics");

    let target = text.lines().nth(line as usize).expect("LINE inside FILE");
    let indent = target.len() - target.trim_start().len();
    let at = Position {
        line,
        character: indent as u32,
    };
    let statement = format!("{}scaling_edit := 1;\n", &target[..indent]);

    match scenario.as_str() {
        "edit" => {
            for round in 0..4 {
                let inserted = round % 2 == 0;
                let change = edit(
                    line,
                    if inserted {
                        &statement
                    } else {
                        ""
                    },
                );

                session.change(&uri, round + 2, &[change]).expect("change");
                session.diagnostics(&uri).expect("diagnostics");
                // As the server runs: a request never starts a compile.
                session.defer_compiles(true);
                drop(session.hover(&uri, at));
                drop(session.definition(&uri, at));
                drop(session.completion(&uri, at));
                session.defer_compiles(false);
            }
        }
        "navigate" => {
            session.defer_compiles(true);

            for (number, text) in text.lines().enumerate() {
                let Some(rest) = text.strip_prefix("    total += ") else {
                    continue;
                };
                let at = Position {
                    line: number as u32,
                    character: (text.len() - rest.len()) as u32,
                };

                drop(session.hover(&uri, at));
                drop(session.definition(&uri, at));
            }
        }
        "completion" => {
            for round in 0..10i32 {
                let typed = format!("{}sc", &target[..indent]);
                let at = Position {
                    line,
                    character: typed.len() as u32,
                };

                session
                    .change(&uri, round * 2 + 2, &[edit(line, &format!("{typed}\n"))])
                    .expect("change");
                session.defer_compiles(true);
                drop(session.completion(&uri, at));
                session.defer_compiles(false);
                session
                    .change(&uri, round * 2 + 3, &[edit(line, "")])
                    .expect("change");
                session.diagnostics(&uri).expect("diagnostics");
            }
        }
        other => panic!("unknown scenario {other}"),
    }
}
