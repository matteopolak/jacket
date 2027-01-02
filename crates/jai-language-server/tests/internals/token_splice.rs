//! After an edit inside one procedure body, the semantic tokens are the last classification
//! with that body classified again, and equal what classifying the whole document gives.
use jai_language_server::{DocumentUri, Position, Range, Session, TextChange};
use test_support::lsp::{project, session, uri_of};

const PROGRAM: &str = "\
Point :: struct { x: int; y: int; }
scale :: (p: Point, by: int) -> Point {
    q := p;
    q.x = q.x * by;
    return q;
}
total :: (n: int) -> int {
    sum := 0;
    for 0..n - 1 { sum += it; }
    return sum;
}
shout :: (s: string) -> string {
    return s;
}
main :: () {
    a := Point.{1, 2};
    b := scale(a, 3);
    t := total(b.x);
    print(\"%\\n\", t);
}
";

struct Rng(u64);

impl Rng {
    fn next(&mut self, bound: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) as usize) % bound
    }
}

fn position(text: &str, byte: usize) -> Position {
    let before = &text[..byte];
    let line = before.matches('\n').count() as u32;
    let start = before.rfind('\n').map_or(0, |n| n + 1);

    Position {
        line,
        character: text[start..byte].encode_utf16().count() as u32,
    }
}

fn edit(
    s: &mut Session,
    uri: &DocumentUri,
    version: i32,
    text: &mut String,
    at: usize,
    cut: usize,
    put: &str,
) {
    let range = Range {
        start: position(text, at),
        end: position(text, at + cut),
    };

    s.change(
        uri,
        version,
        &[TextChange {
            range: Some(range),
            range_length: None,
            text: put.into(),
        }],
    )
    .unwrap();
    text.replace_range(at..at + cut, put);
}

/// The byte ranges between the braces that open a procedure body (the line ends with `{`)
/// and the `}` that starts the line closing it.
fn bodies(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut open = None;
    let mut line_start = 0;

    for line in text.split_inclusive('\n') {
        let end = line_start + line.len();

        if open.is_none() && line.trim_end().ends_with('{') && line.contains(") ") {
            open = Some(end);
        } else if let (Some(from), true) = (open, line.starts_with('}')) {
            out.push((from, line_start));
            open = None;
        }

        line_start = end;
    }

    out
}

#[test]
fn the_tokens_after_body_edits_are_the_whole_classification() {
    let dir = project("token-splice", &[("main.jai", PROGRAM)]);
    let uri = uri_of(&dir.join("main.jai"));
    let mut live = session();
    // Gets the same edits and always classifies the whole document, never from a kept
    // classification: `semantic_tokens_in` does not use one.
    let mut whole_doc = session();
    let everything = Range {
        start: Position {
            line: 0,
            character: 0,
        },
        end: Position {
            line: u32::MAX,
            character: 0,
        },
    };
    let mut text = PROGRAM.to_string();
    let mut rng = Rng(7);
    // What typing in a body mostly is, and what breaks the text, a sixth as often.
    let tidy = [
        " ", "1", "sum", "z := 4;", "it", "by", " + 1", "\n", "q", "p.y", "9", "x", "    ",
    ];
    let broken = [".", "(", ")", ";", " = ", "\"", "/", "{", "scale(", "a"];
    let (mut spliced, mut whole) = (0, 0);
    let mut version = 1;

    live.open(uri.clone(), 1, text.clone()).unwrap();
    whole_doc.open(uri.clone(), 1, text.clone()).unwrap();
    let _ = live.diagnostics(&uri).unwrap();
    let _ = whole_doc.diagnostics(&uri).unwrap();

    live.semantic_tokens(&uri).unwrap();

    for step in 0..70 {
        let blocks = bodies(&text);

        if blocks.is_empty() {
            break;
        }

        let (from, to) = blocks[rng.next(blocks.len())];
        let mut at = from + rng.next(to - from + 1);

        if at > text.len() {
            at = text.len();
        }

        for back in 0..4 {
            if text.is_char_boundary(at) {
                break;
            }

            at -= back;
        }

        let cut = usize::from(rng.next(3) == 0 && at < to);
        let put = if cut == 1 && rng.next(2) == 0 {
            ""
        } else if rng.next(6) == 0 {
            broken[rng.next(broken.len())]
        } else {
            tidy[rng.next(tidy.len())]
        };

        let removed = text[at..at + cut].to_string();

        for (label, at, cut, put) in [
            ("edit", at, cut, put.to_string()),
            // Most edits are taken back, so the text keeps its shape; the rest pile up.
            ("undo", at, put.len(), removed),
        ] {
            if label == "undo" && tidy.contains(&put.as_str()) && rng.next(8) == 0 {
                break;
            }

            version += 1;
            let mut again = text.clone();

            edit(&mut whole_doc, &uri, version, &mut again, at, cut, &put);
            edit(&mut live, &uri, version, &mut text, at, cut, &put);
            // What the editor shows first: the check, which replaces the body in the compile.
            let _ = live.diagnostics(&uri).unwrap();
            let _ = whole_doc.diagnostics(&uri).unwrap();
            let before = live.text_work().classified_pieces;
            let got = live.semantic_tokens(&uri).unwrap();
            let used = live.text_work().classified_pieces - before;
            let start = whole_doc.text_work().classified_pieces;
            let want = whole_doc.semantic_tokens_in(&uri, everything).unwrap();
            let all = whole_doc.text_work().classified_pieces - start;

            if got != want {
                let first = got.iter().zip(&want).position(|(a, b)| a != b);

                panic!(
                    "step {step} {label}: {put:?} at {at} (cut {cut}); {} tokens, wanted {}; first difference {:?} {:?} in\n{text}",
                    got.len(),
                    want.len(),
                    first.map(|i| got[i]),
                    first.map(|i| want[i]),
                );
            }

            // Taking an edit back returns the text to what the compile checked, which has no
            // replaced body to point at: the whole document is classified then.
            if label == "edit" {
                spliced += used;
                whole += all;
            }
        }
    }

    // The edits that break the text, and the ones the compile cannot take into a kept body,
    // classify everything; the rest only their body.
    assert!(
        spliced * 3 < whole,
        "edits classify a third of the document at most: {spliced} of {whole}"
    );
}

#[test]
fn typing_in_a_body_classifies_that_body_only() {
    let dir = project("token-splice-body", &[("main.jai", PROGRAM)]);
    let uri = uri_of(&dir.join("main.jai"));
    let mut s = session();
    let mut text = PROGRAM.to_string();

    s.open(uri.clone(), 1, text.clone()).unwrap();
    let _ = s.diagnostics(&uri).unwrap();
    let first = s.text_work().classified_pieces;

    s.semantic_tokens(&uri).unwrap();
    let whole = s.text_work().classified_pieces - first;
    let at = text.find("q := p;").unwrap() + "q := p".len();

    edit(&mut s, &uri, 2, &mut text, at, 0, " + 1");
    let _ = s.diagnostics(&uri).unwrap();
    let before = s.text_work().classified_pieces;
    let tokens = s.semantic_tokens(&uri).unwrap();
    let body = s.text_work().classified_pieces - before;

    assert!(body * 4 < whole, "{body} pieces of {whole} for one body");
    assert!(
        tokens
            .iter()
            .any(|t| t.kind == jai_language_server::SemanticTokenKind::Number)
    );
    // The same text again is the same answer, with nothing classified.
    let before = s.text_work().classified_pieces;

    assert_eq!(s.semantic_tokens(&uri).unwrap(), tokens);
    assert_eq!(s.text_work().classified_pieces, before);
}
