//! Lexing an edited text from the lexing before it gives the tokens and comments of a lexing of
//! the whole text, whatever the edit (the text that was lexed cleanly or not).
use crate::lexer::relex;
use crate::parser::Syntax;
use crate::source::FileId;

const SOURCE: &str = "\
#import \"Basic\";
// A line comment.
Point :: struct {
    x: int; // beside it
    y: float;
}

/* a block
   comment */
total :: (p: Point, scale: float) -> float {
    text := \"a string\\n\";
    here := #string END
first line of text
second line
END
    n := 0x1F + 12 + 3;
    for 0..n {
        if it > 2 return p.y * scale;
    }

    return p.x + 1.5;
}

main :: () {
    p: Point;
    print(\"%\\n\", total(p, 2.0));
}
";

/// Edits that change what the text around them is: they open and close strings, comments and
/// blocks, and break lines.
const PIECES: &[&str] = &[
    "",
    " ",
    "x",
    "\n",
    "\n\n",
    "\"",
    "/*",
    "*/",
    "//",
    "{",
    "}",
    "#string E\n",
    "\nE\n",
    "name :: 12;\n",
    "1.25",
    " := ",
    "@note ",
    ";",
];

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;

        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % n as u64) as usize
    }
}

/// `edited` has the tokens, comments and errors of `whole`, a lexing of the same text.
fn agree(edited: &Syntax, whole: &Syntax) -> Result<(), String> {
    if let Some(why) = edited.lexed.difference(&whole.lexed) {
        return Err(why);
    }

    if let Some(why) = edited.difference(whole) {
        return Err(why);
    }

    let (x, y) = (edited.parse.tokens.last(), whole.parse.tokens.last());

    if x.map(|t| (t.span, t.newline_before)) != y.map(|t| (t.span, t.newline_before)) {
        return Err("the parser's end marker differs".into());
    }

    Ok(())
}

/// Many edits in a row, each lexed from the one before it, against a lexing of the whole text.
fn run(source: &str, seeds: std::ops::Range<u64>, steps: usize) -> usize {
    let mut relexed = 0;

    for seed in seeds {
        let mut rng = Rng(seed);
        let mut text = source.to_string();
        let mut syntax = Syntax::new(FileId(0), &text);

        for step in 0..steps {
            let mut at = rng.below(text.len() + 1);

            while !text.is_char_boundary(at) {
                at -= 1;
            }

            let mut end = (at + rng.below(24)).min(text.len());

            while !text.is_char_boundary(end) {
                end -= 1;
            }

            let piece = PIECES[rng.below(PIECES.len())];
            let mut next = text.clone();

            next.replace_range(at..end, piece);

            let whole = Syntax::new(FileId(0), &next);
            let edited = Syntax::edited(FileId(0), &next, &syntax.basis(), &text);

            if let Err(why) = agree(&edited, &whole) {
                panic!("seed {seed} step {step}: {why}\nedit {at}..{end} to {piece:?}");
            }

            // Whether the lines were lexed alone: a text that lexes cleanly, before and after.
            if syntax.lexed.errors.is_empty()
                && whole.lexed.errors.is_empty()
                && relex(
                    FileId(0),
                    syntax.lexed.tokens.list(),
                    &syntax.lexed.comments,
                    &text,
                    &next,
                )
                .is_some()
            {
                relexed += 1;
            }

            text = next;
            syntax = edited;
        }
    }

    relexed
}

#[test]
fn an_edited_text_has_the_tokens_of_a_lexing_of_the_whole() {
    let (seeds, steps, least) = if cfg!(miri) {
        (0..1, 2, 0)
    } else {
        (0..400, 40, 500)
    };
    let relexed = run(SOURCE, seeds, steps);

    assert!(relexed > least, "only {relexed} edits were lexed alone");
}

#[test]
fn a_file_of_the_standard_library_has_the_tokens_of_a_lexing_of_the_whole() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../stdlib/Basic");
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "jai"))
        .collect();

    files.sort();

    // Miri lexes the start of one file a few times.
    let (count, seeds, steps) = if cfg!(miri) {
        (1, 0..1, 3)
    } else {
        (6, 0..4, 25)
    };

    assert!(
        files.len() >= count,
        "stdlib/Basic has only {} `.jai` files",
        files.len()
    );

    for file in files.into_iter().take(count) {
        let mut text = std::fs::read_to_string(&file).unwrap();

        if cfg!(miri) {
            text.truncate(
                (0..=1500.min(text.len()))
                    .rev()
                    .find(|&i| text.is_char_boundary(i))
                    .unwrap_or(0),
            );
        }

        run(&text, seeds.clone(), steps);
    }
}

#[test]
fn a_shebang_is_skipped_only_at_the_start_of_the_text() {
    let (old_text, text) = ("x := 1;\n#if", "x := 1;\n#!");
    let old = Syntax::new(FileId(0), old_text);
    let edited = Syntax::edited(FileId(0), text, &old.basis(), old_text);
    let whole = Syntax::new(FileId(0), text);

    assert!(whole.diagnostics().next().is_some());
    agree(&edited, &whole).unwrap();
}
