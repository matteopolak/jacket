//! An edit of white space and comments only keeps the compile.

use jai_language_server::{CompileKind, Position, Session, TextChange};
use test_support::lsp::{at_nth, session, uri};

const PROGRAM: &str = "#import \"Basic\";\n\nsquare :: (x: int) -> int { return x * x; }\n\nTABLE :: #run square(4);\n\n// Adds one.\nnext :: (x: int) -> int { return x + 1; }\n\nmain :: () {\n    unused := 3;\n    print(\"%\\n\", next(TABLE));\n}\n";

fn change(s: &mut Session, version: i32, text: &str) {
    s.change(
        &uri(),
        version,
        &[TextChange {
            range: None,
            range_length: None,
            text: text.into(),
        }],
    )
    .unwrap();
}

/// What the editor shows of `text`: diagnostics, colors, and hover and definition of the names
/// the program declares.
fn answers(s: &Session, text: &str) -> String {
    let mut out = format!(
        "{:?}\n{:?}\n",
        s.diagnostics(&uri()).unwrap(),
        s.semantic_tokens(&uri()).unwrap()
    );

    for name in ["square(4)", "TABLE ::", "next(TABLE)", "TABLE));"] {
        if !text.contains(name) {
            continue;
        }

        let at: Position = at_nth(text, name, 0, 1);

        out += &format!(
            "{name}: {:?} {:?}\n",
            s.hover(&uri(), at).unwrap(),
            s.definition(&uri(), at).unwrap()
        );
    }

    out
}

/// Opens `base`, then changes to each of `texts` in turn: the compiles each change made, after
/// checking that every answer is the one a session that opened that text gives.
fn kinds_of(base: &str, texts: &[String]) -> Vec<Vec<CompileKind>> {
    let mut s = session();

    s.record_compile_log(true);
    s.open(uri(), 1, base.into()).unwrap();
    answers(&s, base);

    texts
        .iter()
        .zip(2..)
        .map(|(text, version)| {
            let before = s.compile_log().len();

            change(&mut s, version, text);
            let kept = answers(&s, text);
            let kinds = s.compile_log()[before..].iter().map(|r| r.kind).collect();
            let mut fresh = session();

            fresh.open(uri(), 1, text.clone()).unwrap();
            assert_eq!(kept, answers(&fresh, text), "after {text:?}");
            kinds
        })
        .collect()
}

#[test]
fn white_space_and_comments_between_declarations_keep_the_compile() {
    let edits = [
        format!("{PROGRAM}\n"),
        format!("{PROGRAM}\n// The end."),
        PROGRAM.replace("\nTABLE ::", "\n\n\nTABLE ::"),
        PROGRAM.replace("#run square(4);", "#run square(4); // sixteen"),
        PROGRAM.replace("// Adds one.", "// Adds 1 to `x`.\n// Twice."),
        PROGRAM.replace("\nnext ::", "\n/* a /* nested */ comment */\nnext ::"),
        PROGRAM.replace("\nmain ::", "\n// TODO: say more\n\nmain ::"),
        PROGRAM.to_owned(),
    ];

    for (text, kinds) in edits.iter().zip(kinds_of(PROGRAM, &edits)) {
        assert_eq!(kinds, [CompileKind::Trivia], "{text:?}");
    }
}

#[test]
fn a_comment_typed_a_character_at_a_time_keeps_the_compile() {
    let typed = "// why\n";
    let at = PROGRAM.find("next ::").unwrap();
    // The first slash alone is code.
    let edits: Vec<String> = (2..=typed.len())
        .map(|n| {
            format!(
                "{}{}\n{}",
                &PROGRAM[..at],
                typed[..n].trim_end(),
                &PROGRAM[at..]
            )
        })
        .collect();
    let kinds = kinds_of(PROGRAM, &edits);

    assert!(
        kinds[1..]
            .iter()
            .all(|k| k.iter().all(|&k| k == CompileKind::Trivia)),
        "{kinds:?}"
    );
}

#[test]
fn a_line_compile_time_code_read_is_checked_again_when_it_moves() {
    let base = "here :: (at := #caller_location) -> s64 { return at.line_number; }\n\nLINE :: #run here();\n\nmain :: () { x := LINE; }\n";
    let edits = [
        // The line stays where it is.
        base.replace("return at.line_number; }", "return at.line_number; } // n"),
        base.replace("\nLINE ::", "\n\nLINE ::"),
    ];
    let kinds = kinds_of(base, &edits);

    assert_eq!(kinds[0], [CompileKind::Trivia]);
    assert_eq!(kinds[1], [CompileKind::Program]);
}

#[test]
fn a_comment_that_takes_in_code_is_checked_again() {
    let edits = [PROGRAM.replace("\nmain ::", "\n/*\nmain ::")];

    assert!(kinds_of(PROGRAM, &edits)[0].contains(&CompileKind::Program));
}

#[test]
fn a_comment_lints_read_as_settings_is_checked_again() {
    let edits = [PROGRAM.replace(
        "    unused := 3;",
        "    // jailint: allow(unused_variable)\n    unused := 3;",
    )];
    let kinds = kinds_of(PROGRAM, &edits);

    assert!(!kinds[0].contains(&CompileKind::Trivia), "{kinds:?}");
}

#[test]
fn a_file_compile_time_code_reads_is_checked_again() {
    let base = "#import \"Basic\";\n#import \"File\";\n\nread_self :: () -> int {\n    text := read_entire_file(\"main.jai\");\n    return text.count;\n}\n\nSIZE :: #run read_self();\n\nmain :: () { x := SIZE; }\n";
    let edits = [format!("{base}\n// longer\n")];

    assert_eq!(kinds_of(base, &edits)[0], [CompileKind::Program]);
}
