//! How long jailsp takes to answer after an edit inside a procedure body.
//!
//! `cargo run --release -p jai-language-server --example edit_bench -- [--edits N] [--stdlib DIR] DIR FILE LINE`
//!
//! DIR is opened as a workspace folder and FILE (under it) as the one open document, as an
//! editor would. Each round inserts a statement before 1-based LINE (or removes the one inserted
//! last time), then asks what an editor asks after an edit: diagnostics with lints, then, with
//! compiles deferred as the server runs them, hover, definition, references, completion and
//! signature help at the line, and the document's semantic tokens, inlay hints and code
//! actions. Prints each round's time and how many compiles it started.
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use jai_language_server::{
    DocumentUri, Environment, Limits, Position, Range, Session, Stage, TextChange,
};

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

fn main() {
    let mut edits: i32 = 6;
    let mut stdlib = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../stdlib");
    let mut rest = Vec::new();
    let mut args = std::env::args().skip(1);

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--edits" => edits = args.next().and_then(|n| n.parse().ok()).expect("--edits N"),
            "--stdlib" => stdlib = PathBuf::from(args.next().expect("--stdlib DIR")),
            _ => rest.push(arg),
        }
    }

    let [dir, file, line] = rest.as_slice() else {
        panic!("usage: edit_bench [--edits N] [--stdlib DIR] DIR FILE LINE");
    };
    let dir = jaic::paths::canonicalize_or_absolute(dir).expect("a directory");
    let file = jaic::paths::canonicalize_or_absolute(file).expect("a file");
    let line: u32 = line.parse::<u32>().expect("a line number") - 1;
    let text = std::fs::read_to_string(&file).expect("a readable file");
    let target = text.lines().nth(line as usize).expect("LINE inside FILE");
    let indent = target.len() - target.trim_start().len();
    let statement = format!("{}bench_edit := 1;\n", &target[..indent]);
    let uri = DocumentUri::parse(&format!("file://{}", file.display())).expect("a file URI");

    let mut session = Session::new(Limits::default(), environment(stdlib));

    session.set_workspace_folders(vec![dir]);
    let started = Instant::now();

    session.open(uri.clone(), 1, text).expect("open");
    let answer = |session: &Session, inserted: bool| {
        let line = line + inserted as u32;
        let at = Position {
            line,
            character: indent as u32,
        };
        let whole = Range {
            start: Position {
                line: 0,
                character: 0,
            },
            end: Position {
                line: u32::MAX,
                character: 0,
            },
        };
        let mut times = Vec::new();
        let mut timed = |name: &'static str, request: &mut dyn FnMut()| {
            let started = Instant::now();

            request();
            times.push((name, started.elapsed().as_secs_f64() * 1e3));
        };
        let mut diagnostics = 0;
        let mut hover = false;

        timed("diagnostics", &mut || {
            diagnostics = session.diagnostics(&uri).expect("diagnostics").len();
        });
        // As the server runs (see `main.rs`): a request never compiles.
        session.defer_compiles(true);
        timed("hover", &mut || {
            hover = session.hover(&uri, at).expect("hover").is_some();
        });
        timed("definition", &mut || drop(session.definition(&uri, at)));
        timed("references", &mut || {
            drop(session.references(&uri, at, true));
        });
        timed("completion", &mut || drop(session.completion(&uri, at)));
        timed("signature", &mut || drop(session.signature_help(&uri, at)));
        timed("tokens", &mut || drop(session.semantic_tokens(&uri)));
        timed("hints", &mut || drop(session.inlay_hints(&uri, whole)));
        timed("actions", &mut || drop(session.code_actions(&uri, whole)));
        session.defer_compiles(false);

        let line: Vec<String> = times
            .iter()
            .map(|(name, ms)| format!("{name} {ms:.0}"))
            .collect();

        println!("  ms: {}", line.join(", "));

        (diagnostics, hover)
    };
    let (diagnostics, hover) = answer(&session, false);

    println!(
        "open: {:.0} ms, {} compiles, {diagnostics} diagnostics, hover {hover}",
        started.elapsed().as_secs_f64() * 1e3,
        session.compile_counts().0
    );
    let mut total = 0.0;
    let mut total_first = 0.0;

    for round in 0..edits {
        let inserted = round % 2 == 0;
        let at = Position {
            line,
            character: 0,
        };
        let range = if inserted {
            Range {
                start: at,
                end: at,
            }
        } else {
            Range {
                start: at,
                end: Position {
                    line: line + 1,
                    character: 0,
                },
            }
        };
        let change = TextChange {
            range: Some(range),
            range_length: None,
            text: if inserted {
                statement.clone()
            } else {
                String::new()
            },
        };
        let before = session.compile_counts().0;
        let started = Instant::now();

        session.change(&uri, round + 2, &[change]).expect("change");
        // What an editor shows first: the compile's findings, before the lints.
        let first = session.staged_unless_interrupted(Stage::Compile).is_some();
        let first_ms = started.elapsed().as_secs_f64() * 1e3;
        let first_compiles = session.compile_counts().0 - before;
        let (diagnostics, hover) = answer(&session, inserted);
        let ms = started.elapsed().as_secs_f64() * 1e3;

        total += ms;
        total_first += first_ms;
        println!(
            "edit {round}: first publication {first_ms:.0} ms ({first_compiles} compiles, {first}), all {ms:.0} ms, {} compiles, {diagnostics} diagnostics, hover {hover}",
            session.compile_counts().0 - before
        );
    }

    // Every compile is over: the profile (`jaic -profile`) covers them all.
    drop(session);

    if let Some(report) = jaic::interp::profile::report(30) {
        eprintln!("{report}");
    }

    if edits > 0 {
        println!(
            "mean edit: first publication {:.0} ms, all {:.0} ms",
            total_first / edits as f64,
            total / edits as f64
        );
    }
}
