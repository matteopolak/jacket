use std::path::{Path, PathBuf};

use super::*;
use crate::lexer::{Tok, Token, lex};
use crate::source::FileId;

fn body(text: &str) -> Option<BodyEnd> {
    let open = text.find('{').unwrap();

    skip_body(text.as_bytes(), open + 1, &["import"])
}

fn close_of(text: &str) -> Option<usize> {
    body(text).map(|end| end.close)
}

#[test]
fn braces_in_strings_and_comments_do_not_count() {
    for text in [
        "f :: () { a := \"}\"; }",
        "f :: () { a := \"\\\"}\"; }",
        "f :: () { a := \"{{{\"; }",
        "f :: () { // } \n }",
        "f :: () { /* } */ }",
        "f :: () { /* /* } */ } */ }",
        "f :: () { @\"}\" x; }",
        "f :: () { x := 1; @note(}) }",
        "f :: () { s := #string END\n}\nEND\n; }",
        "f :: () { s := #string,cr END\n  }\n  END\n; }",
        "f :: () { g :: () { { } }; }",
        "f :: () { x := .{ 1, 2 }; }",
    ] {
        let close = text.rfind('}').unwrap();

        assert_eq!(close_of(text), Some(close), "{text:?}");
    }
}

#[test]
fn a_body_that_does_not_end_is_not_skipped() {
    for text in [
        "f :: () { x := 1;",
        "f :: () { x := \"}; }",
        "f :: () { /* } }",
        "f :: () { // } ",
        "f :: () { s := #string END\n}\n",
        "f :: () { s := #string END junk\n}\nEND\n }",
        "f :: () { s := #string\n }",
        "f :: () { @a( }",
        "f :: () { @a\"b }",
        "f :: () { { } ",
    ] {
        assert_eq!(close_of(text), None, "{text:?}");
    }
}

#[test]
fn a_body_that_imports_is_not_skipped() {
    assert_eq!(close_of("f :: () { #import \"Basic\"; }"), None);
    assert_eq!(close_of("f :: () { # import \"Basic\"; }"), None);
    assert!(close_of("f :: () { \"#import\"; // #import\n }").is_some());
    assert!(close_of("f :: () { #importer; }").is_some());
}

#[test]
fn a_newline_before_the_close_is_found_as_the_lexer_finds_it() {
    for (text, newline) in [
        ("f :: () { x }", false),
        ("f :: () { x\n}", true),
        ("f :: () { x; /* a */ }", false),
        ("f :: () { x; /* a\n */ }", true),
        ("f :: () { x; // a\n}", true),
        ("f :: () { x; /* a\n*/ /* b */ \t}", true),
        ("f :: () { /* a\n*/ x }", false),
        ("f :: () { \"a\nb\" }", false),
        ("f :: () { s := #string E\na\nE\n}", true),
        ("f :: () { s := #string E\na\nE }", false),
        ("f :: () { x;\u{a0}\n\u{a0}}", true),
        ("f :: () { x;\u{a0}}", false),
        ("f :: () {\n}", true),
        ("f :: () { }", false),
        ("f :: () { g :: () { x\n} }", false),
        ("f :: () { g :: () { x } \n}", true),
    ] {
        assert_eq!(body(text).map(|end| end.newline), Some(newline), "{text:?}");
    }
}

/// The index of the `}` token that matches the `{` token at `open`.
fn matching(tokens: &[Token], open: usize) -> Option<usize> {
    let mut depth = 0usize;

    for (i, token) in tokens.iter().enumerate().skip(open) {
        match token.tok {
            Tok::Punct(P::LBrace | P::DotBrace) => depth += 1,
            Tok::Punct(P::RBrace) => {
                depth -= 1;

                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }

    None
}

fn jai_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().collect();

    entries.sort_by_key(std::fs::DirEntry::path);

    for entry in entries {
        let path = entry.path();

        if path.is_dir() {
            jai_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "jai") {
            out.push(path);
        }
    }
}

/// The one file Miri reads: a small one with procedures, structs and a `#if`. Walking the
/// library to choose takes Miri minutes.
fn miri_sample() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../stdlib/Bindings_Generator/tests/driven/bindings-literals.jai")
}

/// For every `{` of every file in `stdlib/` and `examples/`: the scan finds the `}` that the
/// token stream pairs with it, and the newline the token before it is separated by, or
/// declines because the body imports.
#[test]
fn a_skip_ends_where_lexing_the_body_ends() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();

    if cfg!(miri) {
        files.push(miri_sample());
    } else {
        jai_files(&root.join("stdlib"), &mut files);
        jai_files(&root.join("examples"), &mut files);
        assert!(files.len() > 500, "found {} files", files.len());
    }

    let (mut skipped, mut declined) = (0, 0);

    for path in &files {
        let text = std::fs::read_to_string(path).unwrap();
        let Ok(tokens) = lex(FileId(0), &text) else {
            continue;
        };

        for (i, token) in tokens.iter().enumerate() {
            if token.tok != Tok::Punct(P::LBrace) {
                continue;
            }

            let Some(close) = matching(&tokens, i) else {
                continue;
            };
            let imports = tokens[i..close]
                .iter()
                .any(|t| matches!(&t.tok, Tok::Directive(d) if d.as_str() == "import"));
            let found = skip_body(text.as_bytes(), token.span.end as usize, &["import"]);

            if imports {
                assert_eq!(found, None, "{} at {}", path.display(), token.span.start);
                declined += 1;

                continue;
            }

            assert_eq!(
                found,
                Some(BodyEnd {
                    close: tokens[close].span.start as usize,
                    newline: tokens[close].newline_before,
                }),
                "{} at {}",
                path.display(),
                token.span.start
            );
            skipped += 1;
        }
    }

    assert!(
        cfg!(miri) || (skipped > 10_000 && declined > 0),
        "{skipped} skipped, {declined} declined"
    );
}

/// Where the value after the first `::` of `text` ends, as the text between its first and last
/// token.
fn value(text: &str, aggregate: bool) -> Option<&str> {
    let from = text.find("::").unwrap() + 2;
    let reject = ["program_export", "library", "system_library", "import"];
    let suffix = [
        "align",
        "elsewhere",
        "no_reset",
        "deprecated",
        "program_export",
        "type_info_none",
    ];
    let end = skip_value(text.as_bytes(), from, aggregate, &reject, &suffix)?;

    Some(&text[end.start..end.end])
}

#[test]
fn a_value_ends_at_the_semicolon_outside_brackets() {
    for (text, found) in [
        ("A :: 1;", "1"),
        ("A :: 1 + 2 ;", "1 + 2"),
        ("A :: (1, 2)[0];", "(1, 2)[0]"),
        ("A :: \";\" ;", "\";\""),
        ("A :: /* ; */ 3 /* ; */ ;", "3"),
        ("A :: 3 // ;\n;", "3"),
        ("A :: .{ 1, 2 };", ".{ 1, 2 }"),
        (
            "A :: (x: s32) -> s32 #foreign lib;",
            "(x: s32) -> s32 #foreign lib",
        ),
        ("A ::\n\n  4;", "4"),
    ] {
        assert_eq!(value(text, false), Some(found), "{text:?}");
    }
}

#[test]
fn an_aggregate_value_ends_at_its_closing_brace() {
    for (text, found) in [
        ("S :: struct { a: s32; }", "struct { a: s32; }"),
        (
            "S :: struct { a: [2] s32; b: struct { c: u8; }; }\n",
            "struct { a: [2] s32; b: struct { c: u8; }; }",
        ),
        ("S :: struct { s := \"}\"; } ;", "struct { s := \"}\"; }"),
        ("E :: enum u8 { A; B; }\nT :: 1;", "enum u8 { A; B; }"),
        (
            "S :: struct($T: Type) { a: T; }",
            "struct($T: Type) { a: T; }",
        ),
        ("S :: struct { a: s32; } // done\n", "struct { a: s32; }"),
    ] {
        assert_eq!(value(text, true), Some(found), "{text:?}");
    }
}

#[test]
fn a_value_a_token_scan_would_not_defer_is_declined() {
    for (text, aggregate) in [
        ("A :: 1, 2;", false),
        ("A :: f() { }", false),
        ("A :: 1 @note;", false),
        ("A :: #library \"c\";", false),
        ("A :: #import \"Basic\";", false),
        ("A :: 1 #deprecated;", false),
        ("A :: #string END\nx\nEND\n;", false),
        ("A :: ;", false),
        ("A :: 1", false),
        ("A :: \"open;", false),
        ("S :: struct { a: s32; } #no_padding", true),
        ("S :: struct { a: s32; } + 1;", true),
        ("S :: struct #modify { return true; } { a: s32; }", true),
        ("S :: struct { #library \"c\"; }", true),
        ("S :: struct { a: s32;", true),
        ("S :: struct { a: s32; } S2 :: 1;", true),
    ] {
        assert_eq!(value(text, aggregate), None, "{text:?}");
    }
}

#[test]
fn an_aggregate_followed_by_a_name_on_the_next_line_ends_there() {
    assert!(value("S :: struct { }\nT :: 1;", true).is_some());
    assert!(value("S :: struct { }\n#assert 1;", true).is_some());
    assert!(value("S :: struct { } T :: 1;", true).is_none());
    assert!(value("S :: struct { } /* \n */ T :: 1;", true).is_some());
}

#[test]
fn identifiers_are_counted_outside_what_the_lexer_reads_whole() {
    let counts = identifier_counts(
        "a :: b + a; // c\n/* d */ e := \"f\" + @\"g\" + 0x1f + 2e3;\n#foreign h; x.y.x @note(i) j :: #string END\nk\nEND\n;",
    )
    .unwrap();
    let mut found: Vec<_> = counts.into_iter().collect();

    found.sort_unstable();
    assert_eq!(
        found,
        [
            ("a", 2),
            ("b", 1),
            ("e", 1),
            ("h", 1),
            ("j", 1),
            ("x", 2),
            ("y", 1)
        ]
    );
}

/// A no-break space before a name is a space, so the name is counted without it.
#[test]
fn identifiers_after_a_no_break_space_are_counted() {
    let text = "a :: 1;\n\u{a0}\u{a0}a + b;";

    let mut counts = identifier_counts(text).unwrap();

    counts.sort_unstable();
    assert_eq!(counts, [("a", 2), ("b", 1)]);
}

/// A no-break space after a name ends it, while `µ`, whose first byte is the same, does not.
#[test]
fn a_no_break_space_ends_a_name() {
    let text = "a\u{a0}:= µs\u{a0}+ a\u{a0};";

    let mut counts = identifier_counts(text).unwrap();

    counts.sort_unstable();
    assert_eq!(counts, [("a", 2), ("µs", 1)]);
}

#[test]
fn identifiers_are_not_counted_in_text_the_scan_cannot_follow() {
    for text in ["a := \"open;", "a /* open", "a\\_b := 1;", "a := @\"open"] {
        assert_eq!(identifier_counts(text), None, "{text:?}");
    }
}

/// Every standard library file is counted as its tokens count it.
#[test]
fn identifier_counts_equal_the_counts_of_the_tokens_of_the_standard_library() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../stdlib");
    let mut files = Vec::new();

    if cfg!(miri) {
        files.push(miri_sample());
    } else {
        jai_files(&root, &mut files);
    }

    let mut compared = 0;

    for path in files {
        let text = std::fs::read_to_string(&path).unwrap();
        let Ok(tokens) = lex(FileId(0), &text) else {
            continue;
        };
        let Some(counts) = identifier_counts(&text) else {
            continue;
        };
        let mut expected = crate::fxhash::HashMap::<String, usize>::default();

        for token in &tokens {
            if let Tok::Ident(name) = &token.tok {
                *expected.entry(name.as_str().to_string()).or_insert(0) += 1;
            }
        }

        let found: crate::fxhash::HashMap<String, usize> = counts
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect();

        assert!(found == expected, "{}", path.display());
        compared += 1;
    }

    assert!(cfg!(miri) || compared > 400, "compared {compared} files");
}

/// `is_reserved` asks the lexicon only about names that start with a small letter.
#[test]
fn every_reserved_word_starts_with_a_small_letter() {
    let all = crate::lexicon::WORDS.iter().filter(|word| word.reserved);

    for word in all {
        assert!(super::is_reserved(word.name), "{}", word.name);
    }

    assert!(!super::is_reserved("POLLIN"));
    assert!(!super::is_reserved("trim"));
}

/// `1.{` is the number `1.` and a brace; `Vector4.{` is a name and a literal.
#[test]
fn a_literal_of_a_type_whose_name_ends_in_a_digit_is_stepped_over() {
    let value = |text: &str| super::skip_value(text.as_bytes(), 0, false, &[], &[]);

    for text in ["Vector4.{ 1, 2 };", "v2.[1, 2];", "a.b1.{ };"] {
        assert_eq!(value(text).map(|v| v.end), Some(text.len() - 1), "{text}");
    }

    for text in ["1.{ 1, 2 };", "0x1f1.{ };"] {
        assert_eq!(value(text), None, "{text}");
    }
}

#[test]
fn a_line_ends_at_its_first_newline_wherever_that_is() {
    // Miri interprets too slowly for every length, so it takes those around the 32 bytes the
    // scan steps at a time.
    let lengths: Vec<usize> = if cfg!(miri) {
        vec![0, 1, 31, 32, 33, 63, 64, 65, 99]
    } else {
        (0..100).collect()
    };

    for len in lengths {
        for at in 0..=len {
            let mut text = vec![b'x'; len];

            assert_eq!(line_end(&text, at), len, "{len} from {at}");

            for newline in at..len {
                text[newline] = b'\n';
                assert_eq!(line_end(&text, at), newline, "{len} from {at}");
                text[newline] = b'x';
            }

            // One before the start is not this line's.
            if at > 0 {
                text[at - 1] = b'\n';
                assert_eq!(line_end(&text, at), len, "{len} from {at}");
            }
        }
    }
}

/// A value scan stops at fewer bytes inside brackets than outside them, and finds the same end.
#[test]
fn what_brackets_hold_does_not_end_a_value() {
    for (text, value) in [
        ("f(a, b; c.d);", Some("f(a, b; c.d)")),
        (
            "g(.{1, 2}, .[3; 4], x.[5]);",
            Some("g(.{1, 2}, .[3; 4], x.[5])"),
        ),
        ("h(\";)\", /* ; ) */ 1);", Some("h(\";)\", /* ; ) */ 1)")),
        ("(a.b).c + d[e.f, 2];", Some("(a.b).c + d[e.f, 2]")),
        (
            "T.{a = 1.5, b = V4.{1, 2}};",
            Some("T.{a = 1.5, b = V4.{1, 2}}"),
        ),
        // The number `1.` and a brace.
        ("f(1.{2});", None),
        ("f(1.[2]);", None),
        ("1.{2};", None),
        ("a, b;", None),
        ("f(a));", None),
    ] {
        let end = value_end(text.as_bytes(), 0, 0, false, &[], &[]).map(|(end, _)| end);

        assert_eq!(end.map(|end| &text[..end]), value, "{text}");
    }
}

#[test]
fn a_scan_finds_the_first_stop_wherever_that_is() {
    // Miri interprets too slowly for every byte value, so it takes each one a table stops at
    // and, of the others, the lowest, a plain letter and the two that set the high bit first
    // and last. Every place in the text stays: both 16-byte steps and the tail after them.
    let bytes: Vec<u8> = if cfg!(miri) {
        b"(){}[];,.\"@/#\0x\x80\xff".to_vec()
    } else {
        (0..=255).collect()
    };

    for stops in [&BODY_STOPS, &NESTED_STOPS, &VALUE_STOPS] {
        for &byte in &bytes {
            for at in 0..40 {
                let mut text = [b'x'; 40];

                text[at] = byte;

                let expected = stops[byte as usize].then_some(at);

                assert_eq!(next_stop(&text, 0, stops), expected, "{byte} at {at}");
                assert_eq!(next_stop(&text, at, stops), expected, "{byte} at {at}");
                assert_eq!(next_stop(&text, at + 1, stops), None, "{byte} at {at}");
            }
        }
    }
}
