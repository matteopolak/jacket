//! Incremental equals fresh (`tools/lsp/compare.py`): a server that was edited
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

/// The settings of a run that only adds, removes and replaces top-level declarations.
fn declarations() -> Config {
    Config {
        scenarios: 6,
        full_probes: 24,
        declarations_only: true,
        ..Config::default()
    }
}

/// Declaration edits (see `declaration_edits` in `incremental_scenarios.rs`) on `file` with
/// `seed`: the failures against a fresh server, and the declarations the server replaced in
/// place.
fn declaration_run(file: &'static str, seed: u64) -> (Vec<String>, usize) {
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
        let report = checker::run_incremental(&input, declarations(), Seeded(seed));
        let failures = report
            .failures
            .iter()
            .map(|f| {
                format!(
                    "{file} seed {seed}: {}\nrun again: cargo run -p jai-language-server --example incremental_fuzz -- --seeds {seed}..{} --scenarios 6 --declarations {file}",
                    f.describe(),
                    seed + 1
                )
            })
            .collect();

        (failures, report.declarations)
    })
}

/// Adding, removing and replacing top-level declarations leaves the server answering as a fresh
/// one does, and most of them are replaced in the kept compile.
#[test]
fn declaration_edits_agree_with_a_fresh_server() {
    let mut replaced = 0;
    let mut problems = Vec::new();

    for seed in 1..4 {
        let (failures, declarations) = declaration_run("tests/lsp/incremental/main.jai", seed);

        replaced += declarations;
        problems.extend(failures);
    }

    // Every kind of declaration: what is left of the edits that break the program is checked
    // again, and answers as a fresh server does.
    for seed in 0..2 {
        let (failures, _) = declaration_run("tests/lsp/declarations/main.jai", seed);

        problems.extend(failures);
    }

    assert!(problems.is_empty(), "{}", problems.join("\n\n"));
    assert!(
        replaced > 0,
        "no declaration was replaced in a kept compile"
    );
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
    replay_with(file, script, quick())
}

/// [`replay`] with `config`, whose `full_probes` says how many places of the text are compared.
fn replay_with(file: &'static str, script: Vec<Action>, config: Config) -> Option<String> {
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

        checker::replay(&input, &script, &config)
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

/// Found by `incremental_fuzz --declarations`, seed 1: a failed body keeps the errors it made
/// about a declaration that is replaced again, and the help of the errors that follow an edit in
/// place is the one a fresh server gives.
#[test]
fn declarations_replaced_again_leave_no_old_text_in_the_errors_of_bodies_that_failed() {
    let difference = replay(
        "tests/lsp/typing/main.jai",
        vec![
            step(Op::Change {
                doc: 1,
                edits: vec![edit(
                    (0, 0),
                    (4, 0),
                    "Shape :: (body: Body) -> float {\n    if body.shape == .CIRCLE return 3.14159 * body.size * body.size; // jailint: allow(approx_constant)\n    return body.size * body.size;\n}\n",
                )],
            }),
            step(Op::Observe),
            step(Op::Change {
                doc: 1,
                edits: vec![edit(
                    (17, 0),
                    (17, 0),
                    "zz_2_1 :: (body: Body) -> float {\n    if body.shape == .CIRCLE return 3.14159 * body.size * body.size; // jailint: allow(approx_constant)\n    return body.size * body.size;\n}\n",
                )],
            }),
            step(Op::Observe),
            step(Op::Change {
                doc: 1,
                edits: vec![edit(
                    (5, 0),
                    (5, 0),
                    "area :: (body: Body) -> float {\n    if body.shape == .CIRCLE return 3.14159 * body.size * body.size; // jailint: allow(approx_constant)\n    return body.size * body.size;\n}\n",
                )],
            }),
            step(Op::Observe),
            step(Op::Change {
                doc: 1,
                edits: vec![edit((5, 0), (9, 0), "")],
            }),
            step(Op::Change {
                doc: 1,
                edits: vec![edit((17, 0), (21, 0), "")],
            }),
            step(Op::Change {
                doc: 1,
                edits: vec![edit(
                    (0, 0),
                    (4, 0),
                    "Shape :: enum u8 {\n    CIRCLE;\n    SQUARE;\n}\n",
                )],
            }),
            step(Op::Observe),
            step(Op::Change {
                doc: 1,
                edits: vec![edit(
                    (11, 0),
                    (11, 0),
                    "zz_13_0 :: struct {\n    shape: Shape;\n    size: float;\n    name: string;\n}\n",
                )],
            }),
            step(Op::Observe),
            step(Op::Change {
                doc: 1,
                edits: vec![edit((22, 0), (22, 31), "area :: (body: Body) -> int {")],
            }),
            step(Op::Observe),
            step(Op::Change {
                doc: 1,
                edits: vec![edit(
                    (0, 0),
                    (0, 0),
                    "scaled :: (body: Body, factor: float) -> Body {\n    result := body;\n    result.size = body.size * factor;\n    return result;\n}\n",
                )],
            }),
            step(Op::Observe),
            step(Op::Change {
                doc: 1,
                edits: vec![edit((0, 0), (5, 0), "")],
            }),
            step(Op::Observe),
            step(Op::Change {
                doc: 1,
                edits: vec![edit(
                    (0, 0),
                    (0, 0),
                    "scaled :: (body: Body, factor: float) -> Body {\n    result := body;\n    result.size = body.size * factor;\n    return result;\n}\n",
                )],
            }),
            step(Op::Change {
                doc: 1,
                edits: vec![edit((0, 0), (5, 0), "")],
            }),
            step(Op::Change {
                doc: 1,
                edits: vec![edit((22, 0), (22, 29), "area :: (body: Body) -> float {")],
            }),
            step(Op::Change {
                doc: 1,
                edits: vec![edit((11, 0), (16, 0), "")],
            }),
            step(Op::Observe),
            step(Op::Change {
                doc: 1,
                edits: vec![edit(
                    (5, 0),
                    (10, 0),
                    "Body :: (body: Body) -> float {\n    if body.shape == .CIRCLE return 3.14159 * body.size * body.size; // jailint: allow(approx_constant)\n    return body.size * body.size;\n}\n",
                )],
            }),
            step(Op::Observe),
            step(Op::Change {
                doc: 1,
                edits: vec![edit((21, 0), (24, 0), "")],
            }),
            step(Op::Observe),
        ],
    );

    assert_eq!(difference, None);
}

/// Found by `incremental_fuzz --declarations` over `format.jai`, seed 5: a procedure written over
/// another leaves the unknown name in a struct's member out of the errors.
#[test]
fn writing_a_procedure_over_another_keeps_the_unknown_names_of_a_struct() {
    let difference = replay(
        "stdlib/Extensions/Jai_Format/format.jai",
        vec![step(Op::Change {
            doc: 0,
            edits: vec![edit(
                (89, 0),
                (107, 0),
                "nesting_limit_offset :: (text: string, max_width: int) -> int {\n    count := 0;\n    width := 0;\n\n    for text {\n        c := it;\n        if c == #char \"\\n\" {\n            if width > max_width count += 1;\n            width = 0;\n        } else if c != #char \"\\r\" && (c & 0xC0) != 0x80 {\n            width += 1; // counts code points, not bytes\n        }\n    }\n\n    if width > max_width count += 1;\n\n    return count;\n}\n",
            )],
        })],
    );

    assert_eq!(difference, None);
}

/// Found by `incremental_fuzz --declarations` over `format.jai`, seed 4: removing a procedure
/// leaves the names that used it coloured as procedures.
#[test]
fn removing_a_procedure_leaves_the_names_that_used_it_coloured_as_unknown() {
    let difference = replay(
        "stdlib/Extensions/Jai_Format/format.jai",
        vec![step(Op::Change {
            doc: 0,
            edits: vec![edit((19, 0), (82, 0), "")],
        })],
    );

    assert_eq!(difference, None);
}

/// Found by `incremental_fuzz --declarations` over `format.jai`, seed 10: procedures written over
/// others, one of them again, leave an unknown name out of the errors.
#[test]
fn procedures_written_over_others_leave_every_unknown_name_in_the_errors() {
    let difference = replay(
        "stdlib/Extensions/Jai_Format/format.jai",
        vec![
            step(Op::Change {
                doc: 0,
                edits: vec![edit(
                    (499, 0),
                    (502, 0),
                    "is_blank :: (f: *Formatter, i: int) -> Context_Kind {\n    t := f.tokens[i];\n    if t.kind == {\n        case .IDENT;\n            if one_of(text_of(f, i), KEYWORDS_BEFORE_OPERAND) return .OPERATOR;\n\n            return .OPERAND;\n        case .NUMBER; #through;\n        case .STRING; #through;\n        case .HERE_STRING;\n            return .OPERAND;\n        case .DIRECTIVE;\n            if one_of(directive_name(f, i), OPERAND_DIRECTIVES) return .OPERAND;\n\n            return .OPERATOR;\n        case .PUNCT;\n            text := text_of(f, i);\n            if text == \".*\" || text == \"---\" || text == \")\" || text == \"]\" || text == \"}\" return .OPERAND; // refined by `track`\n\n            return .OPERATOR;\n        case; // Other members deliberately do nothing.\n    }\n\n    return .UNKNOWN;\n}\n",
                )],
            }),
            step(Op::Change {
                doc: 0,
                edits: vec![edit(
                    (525, 0),
                    (543, 0),
                    "long_line_count :: inline (f: *Formatter, i: int) -> string {\n    return token_text(f.src, f.tokens[i]);\n}\n",
                )],
            }),
            step(Op::Change {
                doc: 0,
                edits: vec![edit(
                    (525, 0),
                    (528, 0),
                    "long_line_count :: (text: string, max_width: int) -> int {\n    count := 0;\n    width := 0;\n\n    for text {\n        c := it;\n        if c == #char \"\\n\" {\n            if width > max_width count += 1;\n            width = 0;\n        } else if c != #char \"\\r\" && (c & 0xC0) != 0x80 {\n            width += 1; // counts code points, not bytes\n        }\n    }\n\n    if width > max_width count += 1;\n\n    return count;\n}\n",
                )],
            }),
        ],
    );

    assert_eq!(difference, None);
}

/// Found by `incremental_fuzz --declarations` over `format.jai`, seed 11: a procedure written
/// over several leaves the unknown names its neighbours' signatures held out of the errors.
#[test]
fn a_procedure_written_over_several_leaves_every_unknown_name_in_the_errors() {
    let difference = replay(
        "stdlib/Extensions/Jai_Format/format.jai",
        vec![step(Op::Change {
            doc: 0,
            edits: vec![edit(
                (112, 0),
                (201, 0),
                "check_equivalent :: (f: *Formatter, a: Item, b: Item) {\n    if a.is_import && b.is_import return;\n    if !a.multi_line && !b.multi_line && a.is_import == b.is_import return;\n    add_blank_line(f, a.end, b.start);\n}\n",
            )],
        })],
    );

    assert_eq!(difference, None);
}

/// Found by `incremental_fuzz --declarations` over `examples/chip8`, seed 0: constants and a
/// struct added and taken away again leave a definition naming the library code that read a
/// note, at a line the note no longer has.
#[test]
fn constants_and_a_copied_struct_added_and_taken_away_leave_the_definitions() {
    let cli = "Cli :: struct {\n    rom: string; @Arg(positional, required)\n    preset: string = \"modern\";\n    seed: u32 = 1;\n    cycles_per_frame: int = 12; @Arg(range(1, 10000))\n    cycles: int = 1200; @Arg(range(1, 100000000))\n    scale: int = 6; @Arg(range(1, 16))\n    foreground: string = \"A8FF60\";\n    background: string = \"101820\";\n    no_audio: bool;\n    smoke: bool;\n    window_frames: int; @Arg(range(0, 100000))\n}\n";
    let difference = replay_with(
        "examples/chip8/main.jai",
        vec![
            step(Op::Change {
                doc: 0,
                edits: vec![edit((3, 0), (3, 0), "zz_24_0 :: 1;\n")],
            }),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((4, 0), (4, 0), cli)],
            }),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((3, 0), (3, 0), "zz_28_2 :: 3;\n")],
            }),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((3, 0), (4, 0), "")],
            }),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((4, 0), (17, 0), "")],
            }),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((3, 0), (4, 0), "")],
            }),
        ],
        Config::default(),
    );

    assert_eq!(difference, None);
}

/// Found by `incremental_fuzz --declarations` over `examples/editor`, seed 0: constants and a
/// struct added around the entry's declarations and taken away again leave a definition naming
/// library code a fresh server does not.
#[test]
fn constants_and_a_struct_added_and_taken_away_leave_the_definitions() {
    let difference = replay_with(
        "examples/editor/main.jai",
        vec![
            step(Op::Change {
                doc: 0,
                edits: vec![edit((5, 0), (5, 0), "zz_24_0 :: 1;\n")],
            }),
            step(Op::Change {
                doc: 0,
                edits: vec![edit(
                    (6, 0),
                    (6, 0),
                    "Cli :: struct {\n    target: string = \".\"; @Arg(positional)\n    smoke: bool;\n}\n",
                )],
            }),
            step(Op::Observe),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((5, 0), (5, 0), "zz_28_2 :: 3;\n")],
            }),
            step(Op::Observe),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((5, 0), (6, 0), "")],
            }),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((6, 0), (10, 0), "")],
            }),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((5, 0), (6, 0), "")],
            }),
            step(Op::Observe),
        ],
        Config::default(),
    );

    assert_eq!(difference, None);
}

/// Found by `incremental_fuzz --declarations` over `tests/lsp/partial/custom_iteration.jai`,
/// seed 0: a `for_expansion` written over by a struct and a constant added beside the loop leave
/// the loop's `count` a variable where a fresh server finds a property.
#[test]
fn a_for_expansion_written_over_and_a_constant_added_leave_the_loops_tokens() {
    let difference = replay_with(
        "tests/lsp/partial/custom_iteration.jai",
        vec![
            step(Op::Change {
                doc: 0,
                edits: vec![edit(
                    (6, 0),
                    (12, 0),
                    "for_expansion :: struct {\n    count: int;\n}\n",
                )],
            }),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((2, 0), (2, 0), "zz_6_1 :: walk;\n")],
            }),
        ],
        Config::default(),
    );

    assert_eq!(difference, None);
}

/// Found by `incremental_fuzz --declarations` over `tests/lsp/audit/child-output-modify`, seed 1:
/// a constant added and two declarations taken away leave a name the program uses colored as a
/// variable where a fresh server colors it as a function.
#[test]
fn removing_declarations_after_a_constant_was_added_leaves_the_tokens() {
    let difference = replay_with(
        "tests/lsp/audit/child-output-modify/input.jai",
        vec![
            step(Op::Change {
                doc: 0,
                edits: vec![edit((0, 0), (0, 0), "zz_10_1 :: 2;\n")],
            }),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((16, 0), (20, 0), "")],
            }),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((1, 0), (4, 0), "")],
            }),
        ],
        Config::default(),
    );

    assert_eq!(difference, None);
}

/// Found by `incremental_fuzz --declarations` over `examples/chat`, seed 0: constants, structs and an
/// enum added, written over and taken away, and a declaration renamed, leave a definition naming
/// the library code that read a note.
#[test]
fn declarations_added_written_over_and_renamed_leave_the_definitions() {
    let difference = replay_with(
        "examples/chat/main.jai",
        vec![
            step(Op::Change {
                doc: 0,
                edits: vec![edit((4, 0), (4, 0), "zz_11_0 :: 1;\n")],
            }),
            step(Op::Observe),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((7, 0), (7, 7), "zz_13_1")],
            }),
            step(Op::Observe),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((70, 0), (70, 0), "zz_15_2 :: 3;\n")],
            }),
            step(Op::Observe),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((70, 0), (71, 0), "")],
            }),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((7, 0), (7, 7), "Command")],
            }),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((4, 0), (5, 0), "")],
            }),
            step(Op::Observe),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((27, 0), (27, 0), "zz_24_0 :: 1;\n")],
            }),
            step(Op::Observe),
            step(Op::Change {
                doc: 0,
                edits: vec![edit(
                    (6, 0),
                    (6, 0),
                    "Bot_Args :: struct {\n    address: string = \"127.0.0.1:7979\";\n    roots: string;\n    nick: string = \"bot\";\n    room: string = \"lobby\";\n    duration: s64 = -1; @Arg(value=\"MS\")\n}\n",
                )],
            }),
            step(Op::Observe),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((22, 0), (22, 0), "zz_28_2 :: 3;\n")],
            }),
            step(Op::Observe),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((22, 0), (23, 0), "")],
            }),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((6, 0), (13, 0), "")],
            }),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((27, 0), (28, 0), "")],
            }),
            step(Op::Observe),
            step(Op::Change {
                doc: 0,
                edits: vec![edit(
                    (6, 0),
                    (14, 0),
                    "Command :: struct {\n    port: s64 = 2525; @Arg(range(1, 65535))\n    file: string = \"digest.eml\";\n}\n",
                )],
            }),
            step(Op::Observe),
            step(Op::Change {
                doc: 0,
                edits: vec![edit(
                    (6, 0),
                    (10, 0),
                    "Command :: enum {\n    SERVE;\n    CLIENT;\n    BOT;\n    LOAD;\n    STATS;\n    SMTP_SINK;\n}\n",
                )],
            }),
            step(Op::Observe),
            step(Op::Change {
                doc: 0,
                edits: vec![edit(
                    (79, 0),
                    (91, 0),
                    "main :: struct {\n    address: string = \"127.0.0.1:7979\";\n    roots: string;\n    clients: s64 = 4; @Arg(range(1, 64))\n    rounds: s64 = 10; @Arg(range(1, 10000))\n}\n",
                )],
            }),
            step(Op::Observe),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((27, 0), (27, 11), "zz_40_1")],
            }),
        ],
        Config::default(),
    );

    assert_eq!(difference, None);
}

/// Found by `incremental_fuzz --declarations` over `examples/seek`, seed 3: a declaration
/// renamed leaves a definition naming the library code that read a note of the old name's struct.
#[test]
fn a_renamed_declaration_leaves_the_notes_it_read_with_the_definitions() {
    let difference = replay_with(
        "examples/seek/main.jai",
        vec![step(Op::Change {
            doc: 0,
            edits: vec![edit((16, 0), (16, 3), "zz_0_0")],
        })],
        Config::default(),
    );

    assert_eq!(difference, None);
}

/// Found by `incremental_fuzz --declarations` over `tests/lsp/audit/child-output-modify`, seed 1:
/// a procedure written over by a struct, and a constant added, leave `#assert` failures that a
/// fresh server does not report.
#[test]
fn a_procedure_written_over_by_a_struct_leaves_no_assert_failures_after_a_constant() {
    let difference = replay_with(
        "tests/lsp/audit/child-output-modify/input.jai",
        vec![
            step(Op::Change {
                doc: 0,
                edits: vec![edit(
                    (0, 0),
                    (3, 0),
                    "predicate :: struct {\n    left: s64;\n    right: s64;\n}\n",
                )],
            }),
            step(Op::Observe),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((11, 0), (11, 0), "zz_33_1 :: 2;\n")],
            }),
            step(Op::Observe),
        ],
        Config::default(),
    );

    assert_eq!(difference, None);
}

/// Found by `lsp_typing`: the second call of a procedure taken away takes back the instance its
/// body was checked in; a name typed where the call stood makes it again. The body of the
/// procedure is coloured by that instance, which the tokens of the edited body alone do not
/// carry over.
#[test]
fn a_call_taken_away_and_a_name_typed_in_its_place_leave_the_instances_tokens() {
    let difference = replay_with(
        "fuzz/regressions/lsp_typing/type-after-a-call-cut-short-in-a-shorter-body",
        vec![
            step(Op::Observe),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((3, 29), (3, 61), "")],
            }),
            step(Op::Observe),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((3, 29), (3, 29), " rea")],
            }),
        ],
        Config::default(),
    );

    assert_eq!(difference, None);
}

/// Found by `incremental_fuzz --declarations` over `examples/polymorphism`, seed 1: a declaration
/// renamed and a constant added in the loaded file leave the note of an instance error naming
/// another call than a fresh server's.
#[test]
fn a_renamed_declaration_and_an_added_constant_leave_the_instance_notes() {
    let difference = replay_with(
        "examples/polymorphism/main.jai",
        vec![
            step(Op::Change {
                doc: 1,
                edits: vec![edit((16, 0), (16, 4), "zz_2_1")],
            }),
            step(Op::Change {
                doc: 1,
                edits: vec![edit((67, 0), (67, 0), "zz_4_2 :: 3;\n")],
            }),
        ],
        Config::default(),
    );

    assert_eq!(difference, None);
}

/// Found by `incremental_fuzz --declarations` over `examples/type-variants`, seed 1: types and a
/// procedure added, written over, taken away and restored leave a cast error a fresh server does
/// not report.
#[test]
fn types_and_a_procedure_added_written_over_and_restored_leave_no_cast_error() {
    let difference = replay_with(
        "examples/type-variants/main.jai",
        vec![
            step(Op::Change {
                doc: 0,
                edits: vec![edit((4, 0), (4, 0), "zz_13_0 :: Handle;\n")],
            }),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((2, 0), (2, 0), "Child :: #type,isa Handle;\n")],
            }),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((2, 0), (3, 0), "")],
            }),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((4, 0), (5, 0), "")],
            }),
            step(Op::Change {
                doc: 0,
                edits: vec![edit(
                    (4, 0),
                    (4, 0),
                    "zz_26_0 :: (value: Handle) -> int {\n    return cast(int) value;\n}\n",
                )],
            }),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((4, 0), (7, 0), "")],
            }),
            step(Op::Change {
                doc: 0,
                edits: vec![edit(
                    (3, 0),
                    (4, 0),
                    "Alias :: (value: Handle) -> int {\n    return cast(int) value;\n}\n",
                )],
            }),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((12, 0), (18, 0), "")],
            }),
            step(Op::Change {
                doc: 0,
                edits: vec![edit(
                    (12, 0),
                    (12, 0),
                    "main :: () {\n    a: Handle = 5;\n    b: Alias = 3 * a + 2;\n    child: Child = 13;\n    exit(cast(s32) (cast(int) b + consume(child)));\n}\n",
                )],
            }),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((3, 0), (6, 0), "Alias :: Handle;\n")],
            }),
        ],
        Config::default(),
    );

    assert_eq!(difference, None);
}

/// Found by `incremental_fuzz --declarations` over `examples/polymorphism`, seed 1: a constant
/// added in the loaded file leaves a name in a polymorphic procedure colored as a variable that
/// is not read-only, where a fresh server colors it read-only.
#[test]
fn a_constant_added_beside_a_polymorphic_procedure_leaves_its_tokens() {
    let difference = replay_with(
        "examples/polymorphism/main.jai",
        vec![step(Op::Change {
            doc: 1,
            edits: vec![edit((76, 0), (76, 0), "zz_26_0 :: 1;\n")],
        })],
        Config::default(),
    );

    assert_eq!(difference, None);
}

/// Found by `incremental_fuzz --declarations` over `examples/polymorphism`, seed 1: a constant
/// added after a procedure with a `#modify` block leaves the name its block assigns without the
/// definitions a fresh server finds.
#[test]
fn a_constant_added_after_a_modify_block_leaves_its_definitions() {
    let difference = replay_with(
        "examples/polymorphism/main.jai",
        vec![step(Op::Change {
            doc: 1,
            edits: vec![edit((82, 0), (82, 0), "zz_49_0 :: 1;\n")],
        })],
        Config::default(),
    );

    assert_eq!(difference, None);
}

/// Found by `incremental_fuzz --declarations`, seed 19: removing the struct a module's
/// procedures take and renaming `abs` leaves the calls of `abs` colored as variables, where a
/// fresh server colors them as functions.
#[test]
fn a_struct_removed_and_a_procedure_renamed_leave_the_tokens_of_its_calls() {
    for doc in [1, 2] {
        let difference = replay_with(
            "tests/lsp/incremental/main.jai",
            vec![
                step(Op::Change {
                    doc,
                    edits: vec![edit((0, 0), (5, 0), "")],
                }),
                step(Op::Change {
                    doc,
                    edits: vec![edit((11, 0), (11, 3), "zz_12_1")],
                }),
            ],
            Config::default(),
        );

        assert_eq!(difference, None, "doc {doc}");
    }
}

/// `Cli` stops checking when `Client` goes, so nothing makes `Help(Cli)` or the `Help(Serve)`
/// only its member asked for, and the notes laying that out read are read by nothing.
#[test]
fn an_instance_only_a_forgotten_instance_asked_for_is_forgotten_with_it() {
    let difference = replay_with(
        "tests/lsp/incremental/nested_help.jai",
        vec![
            step(Op::Observe),
            step(Op::Change {
                doc: 0,
                edits: vec![edit((8, 0), (8, 6), "Gone")],
            }),
        ],
        Config::default(),
    );

    assert_eq!(difference, None);
}
