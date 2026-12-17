use std::path::{Path, PathBuf};

use super::*;
use crate::lexer::{Tok, Token, lex};
use crate::source::FileId;

fn body(text: &str) -> Option<BodyEnd> {
    let open = text.find('{').unwrap();

    skip_body(text.as_bytes(), open + 1, false)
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

/// For every `{` of every file in `stdlib/` and `examples/`: the scan finds the `}` that the
/// token stream pairs with it, and the newline the token before it is separated by, or
/// declines because the body imports.
#[test]
fn a_skip_ends_where_lexing_the_body_ends() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();

    jai_files(&root.join("stdlib"), &mut files);
    jai_files(&root.join("examples"), &mut files);
    assert!(files.len() > 500, "found {} files", files.len());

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
            let found = skip_body(text.as_bytes(), token.span.end as usize, false);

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
        skipped > 10_000 && declined > 0,
        "{skipped} skipped, {declined} declined"
    );
}
