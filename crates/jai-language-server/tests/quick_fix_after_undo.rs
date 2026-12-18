//! A quick fix accepted after an earlier fix was applied and undone edits only its own lines.
//!
//! Ours: the edits of a lint fix after a fix at another place was applied and then undone.
use jai_language_server::lints::ActionContext;
use jai_language_server::{CodeAction, Range, TextChange};
use test_support::lsp::{position, session, uri};

fn at(text: &str, marker: &str) -> Range {
    let p = position(text, text.find(marker).unwrap());

    Range {
        start: p,
        end: p,
    }
}

fn fix_at(s: &jai_language_server::Session, text: &str, marker: &str, title: &str) -> CodeAction {
    s.code_actions_in(
        &uri(),
        at(text, marker),
        &ActionContext {
            only: None,
            diagnostics: Vec::new(),
        },
    )
    .unwrap()
    .into_iter()
    .find(|a| a.title == title)
    .unwrap_or_else(|| panic!("no {title:?}"))
}

#[test]
fn a_fix_after_an_applied_and_undone_fix_does_not_reach_back() {
    let filler = "pad :: () {}\n".repeat(60);
    let text = format!(
        "#import \"Basic\";\nis_ready :: () -> bool {{ return true; }}\nmain :: () {{\n    ready := is_ready();\n    if ready == true print(\"ready\\n\");\n}}\n{filler}later :: (mode: int) {{\n    if mode == {{\n        case 1; print(\"loud\\n\");\n    }}\n}}\n"
    );
    let mut s = session();

    s.defer_compiles(true);
    s.open(uri(), 1, text.clone()).unwrap();
    s.diagnostics(&uri()).unwrap();
    let first = fix_at(&s, &text, "ready == true", "Write `ready`");
    let edits = &first.edit.as_ref().unwrap().1;
    let changes: Vec<TextChange> = edits
        .iter()
        .map(|e| TextChange {
            range: Some(e.range),
            range_length: None,
            text: e.new_text.clone(),
        })
        .collect();

    s.change(&uri(), 2, &changes).unwrap();
    s.diagnostics(&uri()).unwrap();
    // Undo: the whole text comes back.
    s.change(
        &uri(),
        3,
        &[TextChange {
            range: None,
            range_length: None,
            text: text.clone(),
        }],
    )
    .unwrap();

    // The editor asks for the lightbulb before the lints of the undone text are published.
    let second = fix_at(&s, &text, "if mode", "Rewrite as an `if`");
    let line = text[..text.find("if mode").unwrap()].lines().count() as u32;

    for e in &second.edit.as_ref().unwrap().1 {
        assert!(
            e.range.start.line + 1 >= line,
            "an edit reaches back to {:?}: {:?}",
            e.range,
            second.edit
        );
    }
}
