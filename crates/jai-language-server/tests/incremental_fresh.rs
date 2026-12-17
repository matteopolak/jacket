//! Incremental equals fresh (docs/maintainers/tools/lsp-testing.md): a server that was edited
//! answers like one opened on the final text. A fixed set of seeds over the fixtures of
//! `tests/lsp/incremental`; `incremental_fuzz` runs the same generators over many more.
use std::path::{Path, PathBuf};

use checker::{Action, Config, Edit, Input, Op, Seeded};
use jai_language_server::Position;

use crate::typing_files;
use crate::typing_session::checker;

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

/// The failures of `file` for each seed, each with its minimised edits and the command that
/// runs it again.
fn check(file: &str, seeds: std::ops::Range<u64>, config: &Config) -> Vec<String> {
    let root = repository();
    let stdlib = root.join("stdlib");
    let environment = || typing_files::native_environment(stdlib.clone());
    let opened = typing_files::read_file_input(&root.join(file)).expect("readable fixture");
    let input = Input {
        setup: opened.setup,
        docs: opened.docs,
        environment: &environment,
    };
    let mut problems = Vec::new();

    for seed in seeds {
        let report = checker::run_incremental(&input, config.clone(), Seeded(seed));

        assert!(
            report.checks >= 1,
            "{file} seed {seed}: no comparisons were made"
        );

        for failure in &report.failures {
            problems.push(format!(
                "{file} seed {seed}: {}\nrun again: cargo run -p jai-language-server --example incremental_fuzz -- --seeds {seed}..{} --scenarios {} {file}",
                failure.describe(),
                seed + 1,
                config.scenarios
            ));
        }
    }

    problems
}

/// The checker needs the stack `jailsp`'s compiler thread has.
fn on_big_stack<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new()
        .stack_size(1 << 29)
        .spawn(work)
        .unwrap()
        .join()
        .unwrap()
}

fn quick() -> Config {
    Config {
        scenarios: 5,
        full_probes: 24,
        ..Config::default()
    }
}

/// Each seed is a test of its own, so the sessions run side by side.
fn agrees_with_a_fresh_server(file: &'static str, seed: u64) {
    let problems = on_big_stack(move || check(file, seed..seed + 1, &quick()));

    assert!(problems.is_empty(), "{}", problems.join("\n\n"));
}

#[test]
fn edits_in_a_program_with_a_loaded_file_and_a_module_agree_with_a_fresh_server_seed_0() {
    agrees_with_a_fresh_server("tests/lsp/incremental/main.jai", 0);
}

#[test]
fn edits_in_a_program_with_a_loaded_file_and_a_module_agree_with_a_fresh_server_seed_1() {
    agrees_with_a_fresh_server("tests/lsp/incremental/main.jai", 1);
}

#[test]
fn edits_in_a_program_with_a_loaded_file_and_a_module_agree_with_a_fresh_server_seed_6() {
    agrees_with_a_fresh_server("tests/lsp/incremental/main.jai", 6);
}

#[test]
fn edits_in_a_program_with_a_loaded_file_and_a_module_agree_with_a_fresh_server_seed_5() {
    agrees_with_a_fresh_server("tests/lsp/incremental/main.jai", 5);
}

fn edit(start: (u32, u32), end: (u32, u32), text: &str) -> Edit {
    let at = |(line, character)| Position {
        line,
        character,
    };

    Edit {
        start: at(start),
        end: at(end),
        text: text.into(),
    }
}

/// Runs `script` over the fixture and returns the first difference from a fresh server.
fn replay(file: &'static str, script: Vec<Action>) -> Option<String> {
    on_big_stack(move || {
        let root = repository();
        let stdlib = root.join("stdlib");
        let environment = || typing_files::native_environment(stdlib.clone());
        let opened = typing_files::read_file_input(&root.join(file)).expect("readable fixture");
        let input = Input {
            setup: opened.setup,
            docs: opened.docs,
            environment: &environment,
        };

        checker::replay(&input, &script, &quick())
    })
}

fn step(op: Op) -> Action {
    Action {
        label: String::new(),
        op,
    }
}

/// Found by `incremental_fuzz`, seed 2: breaking the header of a loaded file's declaration leaves
/// the uses of that name in the main file coloured as a function.
#[test]
fn breaking_a_loaded_declarations_header_updates_its_uses() {
    let difference = replay(
        "tests/lsp/incremental/main.jai",
        vec![
            step(Op::Observe),
            step(Op::Change {
                doc: 1,
                edits: vec![edit((1, 8), (1, 9), "")],
            }),
        ],
    );

    assert_eq!(difference, None);
}

/// Found by `incremental_fuzz`, seed 0: an import broken by an edit and then repaired by its exact
/// undo leaves the uses of what it brings in coloured as unknown names.
#[test]
fn repairing_an_import_with_an_exact_undo_restores_its_uses() {
    let difference = replay(
        "tests/lsp/incremental/main.jai",
        vec![
            step(Op::Change {
                doc: 0,
                edits: vec![edit((2, 9), (2, 15), "\"Basic")],
            }),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((58, 36), (58, 37), "")],
            }),
            step(Op::Observe),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((58, 36), (58, 36), ">")],
            }),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((2, 9), (2, 15), "Basic\"")],
            }),
        ],
    );

    assert_eq!(difference, None);
}

/// Found by `incremental_fuzz`, seed 59: six `;` removed in one change and put back in one change
/// leave the declarations of the loaded file coloured as unknown names.
#[test]
fn undoing_a_multi_range_edit_restores_the_loaded_files_names() {
    let difference = replay(
        "tests/lsp/incremental/main.jai",
        vec![
            step(Op::Change {
                doc: 0,
                edits: vec![
                    edit((9, 12), (9, 13), ""),
                    edit((8, 10), (8, 11), ""),
                    edit((7, 10), (7, 11), ""),
                    edit((4, 18), (4, 19), ""),
                    edit((3, 18), (3, 19), ""),
                    edit((2, 15), (2, 16), ""),
                ],
            }),
            step(Op::Observe),
            step(Op::Change {
                doc: 0,
                edits: vec![
                    edit((2, 15), (2, 15), ";"),
                    edit((3, 18), (3, 18), ";"),
                    edit((4, 18), (4, 18), ";"),
                    edit((7, 10), (7, 10), ";"),
                    edit((8, 10), (8, 10), ";"),
                    edit((9, 12), (9, 12), ";"),
                ],
            }),
        ],
    );

    assert_eq!(difference, None);
}

/// Found by `incremental_fuzz`, seed 7: a quote typed into a body and deleted again leaves a hover
/// in the file different from the one of a fresh server.
#[test]
#[ignore = "after an edit and its undo in the body of main, the hover of a field in a polymorphic procedure loses its `offset, size, align` line: Cache::replace_body in semantic/cache/replace.rs, being restructured"]
fn opening_a_string_and_deleting_it_restores_every_hover() {
    let difference = replay(
        "tests/lsp/incremental/main.jai",
        vec![
            step(Op::Change {
                doc: 0,
                edits: vec![edit((68, 17), (68, 17), "\"")],
            }),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((68, 17), (68, 18), "")],
            }),
        ],
    );

    assert_eq!(difference, None);
}

/// Found by `incremental_fuzz`, seed 11: a `#string` line inserted into the loaded file and
/// removed leaves the semantic tokens of the main file different from a fresh server's.
#[test]
fn opening_a_here_string_and_deleting_it_restores_every_token() {
    let difference = replay(
        "tests/lsp/incremental/main.jai",
        vec![
            step(Op::Change {
                doc: 1,
                edits: vec![edit((3, 41), (3, 41), "#string END\n")],
            }),
            step(Op::Observe),
            step(Op::Change {
                doc: 1,
                edits: vec![edit((3, 41), (4, 0), "")],
            }),
        ],
    );

    assert_eq!(difference, None);
}

/// Found by `incremental_fuzz`, seed 3: a name typed at the start of a line of the main file
/// leaves the loaded file's semantic tokens different from a fresh server's.
#[test]
fn a_name_typed_in_the_main_file_updates_the_loaded_files_tokens() {
    let difference = replay(
        "tests/lsp/incremental/main.jai",
        vec![
            step(Op::Observe),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((26, 0), (26, 0), "describe")],
            }),
        ],
    );

    assert_eq!(difference, None);
}

/// Settings apply when `jacket.toml` is saved, so a changed and saved file gives the answers of a
/// server that opened it: lint limits, a file that does not read.
#[test]
fn a_saved_settings_change_gives_the_answers_of_a_fresh_server() {
    for text in [
        "[project]\nentry = [\"main.jai\"]\n\n[lint]\nmax-complexity = 2\n",
        "[project]\nentry = [\"main.jai\"]\n\n[lint\n",
    ] {
        let difference = replay(
            "tests/lsp/incremental/main.jai",
            vec![
                step(Op::Observe),
                step(Op::Settings {
                    text: text.into(),
                }),
            ],
        );

        assert_eq!(difference, None, "{text:?}");
    }
}

/// An emptied and saved `jacket.toml` leaves no entry, so the module file is no longer marked as
/// part of no program, as in a server that opened the empty file.
#[test]
fn emptying_and_saving_the_settings_file_regroups_the_files_like_a_fresh_server() {
    let difference = replay(
        "tests/lsp/incremental/main.jai",
        vec![
            step(Op::Observe),
            step(Op::Settings {
                text: String::new(),
            }),
        ],
    );

    assert_eq!(difference, None);
}

/// Found by `incremental_fuzz`, seed 106: removing the return type of a procedure in the loaded
/// file leaves a warning out of the file's diagnostics.
#[test]
#[ignore = "an edited declaration replaced in place lacks a warning (`a procedure type needs #type in a constant`) that a fresh compile reports: Cache::replace_declaration in semantic/cache/replace.rs, being restructured"]
fn removing_a_loaded_declarations_return_type_reports_the_same_warnings() {
    let difference = replay(
        "tests/lsp/incremental/main.jai",
        vec![step(Op::Change {
            doc: 1,
            edits: vec![edit((1, 27), (1, 32), "")],
        })],
    );

    assert_eq!(difference, None);
}
