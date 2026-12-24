//! The tree an edit makes from the one before it is the tree of a parse of the whole text, and
//! only the items the edit touches are read again.
use crate::parser::{Syntax, Tree};
use crate::source::FileId;

const SOURCE: &str = "\
#import \"Basic\";
#load \"other.jai\";

// A comment above the first procedure.
first :: (a: int, b: int) -> int {
    c := a + b;
    return c * 2;
}

Point :: struct {
    x: int;
    y: float;
}

/* a block
   comment */
second :: (p: Point) -> float {
    text := \"a string\\n\";
    here := #string END
a line of text
END
    for 0..10 {
        if it > 2 return p.y;
    }

    return p.x + 1.5;
}

#if OS == .WINDOWS {
    third :: () {}
} else {
    third :: () { x := 1; }
}

#insert \"fourth :: () {}\";

#scope_file
hidden :: 3;

main :: () {
    p: Point;
    print(\"%\\n\", second(p));
}
";

/// The tree of `text` after an edit from `old`, which must be the tree of a parse of `text`.
fn edit(old: &str, new: &str) -> (Syntax, Syntax) {
    let before = Syntax::new(FileId(0), old);
    let edited = Syntax::edited(FileId(0), new, &before.basis(), old);
    let whole = Syntax::new(FileId(0), new);

    if let Some(why) = edited.difference(&whole) {
        panic!("{why}\nfrom: {old:?}\nto: {new:?}");
    }

    (before, edited)
}

/// How many items the two trees share.
fn shared(a: &Tree, b: &Tree) -> usize {
    b.items()
        .iter()
        .filter(|item| a.items().iter().any(|old| old.shared_with(item)))
        .count()
}

fn replace(text: &str, find: &str, with: &str) -> String {
    assert!(text.contains(find), "{find:?} is not in the text");
    text.replacen(find, with, 1)
}

#[test]
fn the_items_are_the_statements_of_the_top_level() {
    let tree = Tree::new(FileId(0), SOURCE);
    let starts: Vec<&str> = tree
        .items()
        .iter()
        .map(|item| SOURCE[item.start()..].lines().next().unwrap())
        .collect();

    assert_eq!(
        starts,
        [
            "#import \"Basic\";",
            "#load \"other.jai\";",
            "first :: (a: int, b: int) -> int {",
            "Point :: struct {",
            "second :: (p: Point) -> float {",
            "#if OS == .WINDOWS {",
            "#insert \"fourth :: () {}\";",
            "#scope_file",
            "hidden :: 3;",
            "main :: () {",
        ]
    );
}

#[test]
fn the_spans_of_an_item_are_read_through_its_frame() {
    let tree = Tree::new(FileId(0), SOURCE);
    let item = tree.item_at(SOURCE.find("second ::").unwrap()).unwrap();
    let span = item.frame().span(item.stmts()[0].span);
    let text = &SOURCE[span.start as usize..span.end as usize];

    assert!(
        text.starts_with("second ::") && text.ends_with('}'),
        "{text:?}"
    );
}

#[test]
fn an_edit_in_a_body_reads_that_item_again_and_keeps_the_others() {
    let edited = replace(SOURCE, "return c * 2;", "return c * 22222;");
    let (before, after) = edit(SOURCE, &edited);
    let (old, new) = (&before.parse.tree, &after.parse.tree);

    assert_eq!(new.items().len(), old.items().len());
    assert_eq!(new.reparsed(), 1);
    assert_eq!(shared(old, new), old.items().len() - 1);

    // The items after the edit moved by what it added.
    let (a, b) = (&old.items()[4], &new.items()[4]);

    assert!(a.shared_with(b));
    assert_eq!(b.start(), a.start() + 4);
}

#[test]
fn an_edit_that_adds_an_item_reads_only_the_new_one() {
    let edited = replace(
        SOURCE,
        "Point :: struct {",
        "extra :: 1;\nPoint :: struct {",
    );
    let (before, after) = edit(SOURCE, &edited);

    assert_eq!(
        after.parse.tree.items().len(),
        before.parse.tree.items().len() + 1
    );
    // The item before it looked at the first token of the new one, and the item after it has
    // its line read again.
    assert_eq!(after.parse.tree.reparsed(), 3);
    assert_eq!(
        shared(&before.parse.tree, &after.parse.tree),
        before.parse.tree.items().len() - 2
    );
}

#[test]
fn an_edit_at_the_end_of_the_file_keeps_every_item_before_it() {
    let edited = format!("{SOURCE}\nlast :: 1;\n");
    let (before, after) = edit(SOURCE, &edited);

    // The last item looked at the end of the file, which is where the edit began.
    assert!(
        after.parse.tree.reparsed() <= 2,
        "{}",
        after.parse.tree.reparsed()
    );
    assert!(shared(&before.parse.tree, &after.parse.tree) >= before.parse.tree.items().len() - 1);
}

#[test]
fn an_edit_at_the_start_of_the_file_moves_the_items_after_it() {
    let edited = format!("// first\nnew_first :: 1;\n{SOURCE}");
    let (before, after) = edit(SOURCE, &edited);
    let (old, new) = (&before.parse.tree, &after.parse.tree);

    assert_eq!(new.reparsed(), 3);
    assert_eq!(shared(old, new), old.items().len() - 2);
}

#[test]
fn an_edit_that_opens_a_block_comment_swallows_the_items_after_it() {
    let edited = replace(SOURCE, "Point :: struct {", "/*\nPoint :: struct {");

    edit(SOURCE, &edited);
}

#[test]
fn an_edit_that_closes_a_block_comment_gives_the_items_back() {
    let opened = replace(SOURCE, "Point :: struct {", "/*\nPoint :: struct {");
    let closed = replace(&opened, "second ::", "*/\nsecond ::");

    edit(&opened, &closed);
}

#[test]
fn an_edit_that_opens_a_string_reads_what_follows_as_text() {
    let edited = replace(SOURCE, "c := a + b;", "c := \"a + b;");

    edit(SOURCE, &edited);
}

#[test]
fn an_edit_that_leaves_a_brace_unclosed_agrees_with_a_whole_parse() {
    let edited = replace(SOURCE, "return c * 2;\n}", "return c * 2;\n");
    let (_, after) = edit(SOURCE, &edited);

    assert!(!after.strict());

    // Closing it again gives the tree back, with the items after it kept.
    let (_, repaired) = edit(&edited, SOURCE);

    assert!(repaired.strict());
}

#[test]
fn an_edit_that_adds_a_brace_to_the_end_of_an_item_agrees_with_a_whole_parse() {
    let edited = replace(SOURCE, "return c * 2;\n}", "return c * 2;\n}}");

    edit(SOURCE, &edited);
}

#[test]
fn deleting_the_boundary_between_two_items_joins_them() {
    let edited = replace(SOURCE, "hidden :: 3;\n\nmain", "hidden :: 3;main");
    let (_, after) = edit(SOURCE, &edited);

    assert!(after.strict());

    // A statement that is not finished runs into the next one.
    let joined = replace(SOURCE, "hidden :: 3;", "hidden :: ");

    edit(SOURCE, &joined);
}

#[test]
fn an_edit_in_a_conditional_directive_reads_it_again() {
    let edited = replace(
        SOURCE,
        "third :: () { x := 1; }",
        "third :: () { x := 2; y := 3; }",
    );
    let (_, after) = edit(SOURCE, &edited);

    assert_eq!(after.parse.tree.reparsed(), 1);
}

#[test]
fn an_edit_of_an_insert_a_load_or_an_import_agrees_with_a_whole_parse() {
    for (find, with) in [
        (
            "#insert \"fourth :: () {}\";",
            "#insert \"fifth :: () {}\";",
        ),
        (
            "#load \"other.jai\";",
            "#load \"another.jai\";\n#load \"x.jai\";",
        ),
        ("#import \"Basic\";", "#import \"Basic\"(X = 1);"),
        ("#scope_file", "#scope_export"),
    ] {
        edit(SOURCE, &replace(SOURCE, find, with));
    }
}

#[test]
fn an_edit_in_a_here_string_agrees_with_a_whole_parse() {
    for (find, with) in [
        ("a line of text", "a line of text\nand another"),
        ("a line of text\nEND", "a line of text"),
        ("here := #string END", "here := #string ENDX"),
    ] {
        edit(SOURCE, &replace(SOURCE, find, with));
    }
}

#[test]
fn a_clean_item_keeps_its_tree_while_a_damaged_one_is_read_again() {
    let broken = replace(SOURCE, "c := a + b;", "c := a + ;");
    let (before, after) = edit(SOURCE, &broken);

    assert!(before.strict() && !after.strict());

    // An edit beside the damage reads the damaged item again (it looks at the braces of the
    // whole text) and nothing else.
    let beside = replace(&broken, "hidden :: 3;", "hidden :: 4;");
    let (broken_syntax, after) = edit(&broken, &beside);

    assert_eq!(after.parse.tree.reparsed(), 5);
    assert!(shared(&broken_syntax.parse.tree, &after.parse.tree) >= 5);
}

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

/// Pieces of text that change what is around them: they open and close comments, strings, braces
/// and parentheses, join and split statements, and add whole items.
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
    "(",
    ")",
    ";",
    "[",
    "]",
    "#string E\n",
    "\nE\n",
    "name :: 12;\n",
    "f :: () { return 1; }\n",
    "#if OS == .A {\n",
    "#insert \"a\";",
    "#load \"b\";",
    " := ",
    "@note ",
    ":: struct {",
    "-> int",
    "#scope_file\n",
    "if x {",
    "else",
];

/// Many edits in a row, each made from the one before it, against a parse of the whole text.
fn run(source: &str, seeds: std::ops::Range<u64>, steps: usize) -> (usize, usize) {
    let (mut reused, mut items) = (0, 0);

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

            if let Some(why) = edited.difference(&whole) {
                panic!("seed {seed} step {step}: {why}\nedit {at}..{end} to {piece:?}");
            }

            let tree = &edited.parse.tree;

            // Read through their frames, the statements are where a parse of the text puts them.
            let spans =
                |stmts: &[crate::ast::Stmt], frame: crate::parser::Frame| -> Vec<(u32, u32)> {
                    stmts
                        .iter()
                        .map(|stmt| {
                            let span = frame.span(stmt.span);

                            (span.start, span.end)
                        })
                        .collect()
                };
            let from_items: Vec<(u32, u32)> = tree
                .items()
                .iter()
                .flat_map(|item| spans(item.stmts(), item.frame()))
                .collect();
            let from_file = spans(
                &edited.items_file(&next, 0, next.len()).stmts,
                crate::parser::Frame::WHOLE,
            );

            // A rescanned tree is read whole (`Syntax::items_file`).
            for item in tree.items().iter().filter(|_| !tree.rescanned()) {
                let alone = edited.items_file(&next, item.start(), item.start());

                assert_eq!(
                    spans(&alone.stmts, crate::parser::Frame::WHOLE),
                    spans(item.stmts(), item.frame()),
                    "seed {seed} step {step}: the item at {} read alone\nedit {at}..{end} to {piece:?}",
                    item.start()
                );
            }

            assert_eq!(
                from_items, from_file,
                "seed {seed} step {step}\nedit {at}..{end} to {piece:?}"
            );

            reused += shared(&syntax.parse.tree, tree);
            items += tree.items().len();
            text = next;
            syntax = edited;
        }
    }

    (reused, items)
}

#[test]
fn an_edited_text_has_the_tree_of_a_parse_of_the_whole() {
    let (seeds, steps) = if cfg!(miri) {
        (0..1, 4)
    } else {
        (0..300, 40)
    };
    let (reused, items) = run(SOURCE, seeds, steps);

    // Most of these edits leave text that does not parse, which is read again whole.
    assert!(
        cfg!(miri) || reused * 20 > items,
        "only {reused} of {items} items were kept"
    );
}

#[test]
fn typing_in_the_bodies_of_a_long_file_reads_one_item_each_time() {
    let mut text = String::new();
    // Miri types twice into a short file.
    let (procedures, edits) = if cfg!(miri) {
        (5, 2)
    } else {
        (300, 60)
    };

    for n in 0..procedures {
        text.push_str(&format!(
            "p{n} :: (a: int) -> int {{
    b := a + {n};
    return b;
}}

"
        ));
    }

    let mut rng = Rng(7);
    let mut syntax = Syntax::new(FileId(0), &text);

    for _ in 0..edits {
        let at = text
            .match_indices("return b;")
            .nth(rng.below(procedures))
            .map(|(at, _)| at)
            .unwrap();
        let mut next = text.clone();

        next.insert_str(at, "c := 1;\n    ");

        let edited = Syntax::edited(FileId(0), &next, &syntax.basis(), &text);

        assert!(edited.strict());
        assert_eq!(edited.parse.tree.reparsed(), 1);
        assert_eq!(
            shared(&syntax.parse.tree, &edited.parse.tree),
            procedures - 1
        );
        assert_eq!(edited.difference(&Syntax::new(FileId(0), &next)), None);

        text = next;
        syntax = edited;
    }
}

#[test]
fn a_file_of_the_standard_library_has_the_tree_of_a_parse_of_the_whole() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../stdlib/Basic");
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "jai"))
        .collect();

    files.sort();

    let (count, seeds, steps) = if cfg!(miri) {
        (1, 0..1, 2)
    } else {
        (6, 0..3, 25)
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
                (0..=600.min(text.len()))
                    .rev()
                    .find(|&i| text.is_char_boundary(i))
                    .unwrap_or(0),
            );
        }

        run(&text, seeds.clone(), steps);
    }
}

/// The parse of the whole text the editor made before it read items (a strict parse, and when
/// that fails a recovering parse of every statement), for what a statement's tree depends on.
fn whole_text_parse(text: &str) -> (Vec<crate::ast::Stmt>, Vec<crate::diagnostics::Diagnostic>) {
    let tokens = crate::lexer::lex_ide(FileId(0), text).0;
    let (strict, tokens) = crate::parser::parse_tokens(FileId(0), text, tokens);

    if let Ok(file) = strict {
        return (file.stmts, Vec::new());
    }

    let mut parser = crate::parser::Parser::new(text, tokens);

    parser.recovery = Some(Vec::new());
    parser.index_ide_braces();

    let stmts = parser.parse_file_stmts().unwrap();

    (stmts, parser.recovery.unwrap())
}

#[test]
fn reading_items_gives_the_statements_of_reading_the_whole_text() {
    let (seeds, steps) = if cfg!(miri) {
        (0..1, 4)
    } else {
        (0..300, 30)
    };

    for seed in seeds {
        let mut rng = Rng(seed);
        let mut text = SOURCE.to_string();

        for step in 0..steps {
            let mut at = rng.below(text.len() + 1);

            while !text.is_char_boundary(at) {
                at -= 1;
            }

            let mut end = (at + rng.below(24)).min(text.len());

            while !text.is_char_boundary(end) {
                end -= 1;
            }

            text.replace_range(at..end, PIECES[rng.below(PIECES.len())]);

            let (old, _) = whole_text_parse(&text);
            let new = crate::parser::parse_file_ide(FileId(0), &text).file.stmts;
            let same = old.len() == new.len()
                && old
                    .iter()
                    .zip(&new)
                    .all(|(a, b)| crate::parser::same_shape(a, b));

            assert!(same, "seed {seed} step {step}: {text:?}");
        }
    }
}

#[test]
fn items_file_reads_only_the_items_at_the_range() {
    let syntax = Syntax::new(FileId(0), SOURCE);
    let at = |needle: &str| SOURCE.find(needle).expect("in the source");
    let before = super::items_read();
    let one = syntax.items_file(SOURCE, at("c := a"), at("c := a"));

    assert_eq!(super::items_read() - before, 1);
    assert_eq!(one.stmts.len(), 1);
    assert_eq!(one.stmts[0].span.start as usize, at("first ::"));

    let before = super::items_read();
    let two = syntax.items_file(SOURCE, at("x: int"), at("return p.x"));

    assert_eq!(super::items_read() - before, 2);
    assert_eq!(two.stmts.len(), 2);
}

#[test]
fn items_file_of_the_whole_range_is_the_whole_parse() {
    for text in [
        SOURCE,
        "a :: (x: int {\n  y := \"open\n  z := 1;\n}\nb :: 2;\n",
        "p :: () {\n  s := \"a\nb\";\n  t := 1;\n}\nq :: 3\nr :: ;\n",
    ] {
        let syntax = Syntax::new(FileId(0), text);
        let whole = crate::parser::parse_file_ide(FileId(0), text).file;
        let read = syntax.items_file(text, 0, text.len());
        let spans = |stmts: &[crate::ast::Stmt]| -> Vec<(u32, u32)> {
            stmts.iter().map(|s| (s.span.start, s.span.end)).collect()
        };

        assert_eq!(spans(&read.stmts), spans(&whole.stmts), "{text:?}");
    }
}

#[test]
fn items_file_after_an_edit_reads_the_edited_item_in_the_new_text() {
    let new = SOURCE.replace("c := a + b;", "cc := a + b + 1;\n    d := 2;");
    let (edited, _) = edit(SOURCE, &new);
    let at = new.find("cc :=").expect("edited");
    let read = edited.items_file(&new, at, at);

    assert_eq!(read.stmts.len(), 1);
    assert_eq!(
        read.stmts[0].span.start as usize,
        new.find("first ::").unwrap()
    );
    assert!(read.stmts[0].span.end as usize > at);
}

#[test]
fn a_return_of_named_values_in_parentheses_notes_the_token_after_them() {
    // Reading the item runs the debug check that every read past the near tokens was noted.
    let text = "pair :: () -> (int, int) {\n    return (first = 1, second = 2);\n}\n";
    let file = crate::parser::parse_file_ide(FileId(0), text).file;

    assert_eq!(file.stmts.len(), 1);
}

#[test]
fn a_defer_pop_scope_notes_the_token_after_its_parentheses() {
    let text = "run :: () {\n    push_context,defer_pop(scope_a + scope_b + scope_c) context;\n}\n";
    let file = crate::parser::parse_file_ide(FileId(0), text).file;

    assert_eq!(file.stmts.len(), 1);
}
