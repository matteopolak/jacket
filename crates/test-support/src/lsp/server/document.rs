//! An open document, and how a test points into its text.

use std::fmt::Debug;

use jai_language_server::{Position, Range};


/// An open document.
pub struct Doc {
    pub(super) uri: String,
    pub(super) text: String,
    pub(super) version: i32,
}

impl Doc {
    #[must_use]
    pub fn uri(&self) -> &str {
        &self.uri
    }

    /// The text the server has.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The position `cursor` names.
    #[must_use]
    #[track_caller]
    pub fn position(&self, cursor: impl Cursor) -> Position {
        cursor.position(&self.text)
    }

    /// The range `marked` names: what is between its two `|`, empty at its only one, or all of
    /// it without any.
    #[must_use]
    #[track_caller]
    pub fn range(&self, marked: &str) -> Range {
        let span = Change {
            marked,
            new: "",
        }
        .span(&self.text);

        Range {
            start: crate::lsp::position(&self.text, span.start),
            end: crate::lsp::position(&self.text, span.end),
        }
    }

    /// `position`'s line with a `^` under it.
    pub(super) fn show(&self, position: Position) -> String {
        let line = self
            .text
            .split('\n')
            .nth(position.line as usize)
            .unwrap_or_default();
        let number = position.line + 1;
        let margin = " ".repeat(number.to_string().len());

        format!(
            "{}:{number}:{}\n {number} | {line}\n {margin} | {}^",
            self.uri,
            position.character + 1,
            " ".repeat(position.character as usize)
        )
    }
}

/// A place in a document: marker text (`"copy(|b)"`), or a [`Position`].
pub trait Cursor {
    fn position(&self, text: &str) -> Position;
}

impl Cursor for &str {
    #[track_caller]
    fn position(&self, text: &str) -> Position {
        let (before, after) = self.split_once('|').unwrap_or(("", self));

        assert!(!after.contains('|'), "two `|` in the cursor {self:?}");

        let start = find_once(text, &format!("{before}{after}"), self);

        crate::lsp::position(text, start + before.len())
    }
}

impl Cursor for Position {
    fn position(&self, _: &str) -> Position {
        *self
    }
}

/// One change of a range, as an editor sends while someone types. `marked` is text that occurs
/// exactly once, with `|` around the part `new` takes the place of: `"f(|a, b|)"` replaces the
/// arguments, `"f(a|)"` inserts after `a`, and without a `|` the whole of it is replaced.
#[derive(Clone, Copy, Debug)]
pub struct Change<'a> {
    pub marked: &'a str,
    pub new: &'a str,
}

impl Change<'_> {
    /// The bytes of `text` that are replaced.
    #[track_caller]
    pub(super) fn span(self, text: &str) -> std::ops::Range<usize> {
        let parts: Vec<&str> = self.marked.split('|').collect();
        let (before, replaced, after) = match parts[..] {
            [all] => ("", all, ""),
            [before, after] => (before, "", after),
            [before, replaced, after] => (before, replaced, after),
            _ => panic!("more than two `|` in the change {:?}", self.marked),
        };
        let start = find_once(text, &format!("{before}{replaced}{after}"), self.marked);

        start + before.len()..start + before.len() + replaced.len()
    }
}

/// Where `marker` is in `text`, which must be in one place only.
#[track_caller]
pub(super) fn find_once(text: &str, marker: &str, written: &str) -> usize {
    let mut found = text.match_indices(marker);
    let (start, _) = found
        .next()
        .unwrap_or_else(|| panic!("the marker {written:?} is not in:\n{text}"));

    assert!(
        found.next().is_none(),
        "the marker {written:?} is in more than one place in:\n{text}"
    );
    start
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lsp::server::{Expect, Setup};

    const TEXT: &str = "a := 1;\nb := a + a;\n";

    fn column(cursor: &str) -> (u32, u32) {
        let at = cursor.position(TEXT);

        (at.line, at.character)
    }

    #[test]
    fn a_cursor_is_at_the_start_of_its_marker_or_at_the_bar() {
        assert_eq!(column("b := a"), (1, 0));
        assert_eq!(column("a |+ a"), (1, 7));
    }

    #[test]
    #[should_panic(expected = "more than one place")]
    fn a_marker_that_occurs_twice_is_refused() {
        column(":=");
    }

    #[test]
    #[should_panic(expected = "is not in")]
    fn a_marker_that_does_not_occur_is_refused() {
        column("c :=");
    }

    #[test]
    fn a_change_replaces_what_is_between_the_bars() {
        let replaced = |marked| {
            let change = Change {
                marked,
                new: "",
            };

            &TEXT[change.span(TEXT)]
        };

        assert_eq!(replaced("b := a"), "b := a");
        assert_eq!(replaced("b := |a| + a"), "a");
        assert_eq!(replaced("b |:= a"), "");
    }

    /// The server holds the text the `Doc` says it does: after characters of two, three and
    /// four bytes on the changed line, and with several changes in one notification, each
    /// placed in the text the one before left.
    #[test]
    fn range_changes_leave_the_server_with_the_documents_text() {
        const BEFORE: &str = "main :: () {\n    s := \"é€𝄞\"; first := 1; second := first;\n}\n";
        const AFTER: &str = "main :: () {\n    s := \"é€𝄞𝄞\"; count := true; second := count;\n}\n";
        let (mut server, mut typed) = Setup::lean().open(BEFORE);
        let changes = [
            ("é€𝄞|", "𝄞"),
            ("|first| := 1", "count"),
            (":= |1|;", "true"),
            ("second := |first|", "count"),
        ];

        server.change(
            &mut typed,
            &changes.map(|(marked, new)| Change {
                marked,
                new,
            }),
        );

        assert_eq!(typed.text(), AFTER);

        let (mut fresh_server, fresh) = Setup::lean().open(AFTER);

        for cursor in ["count :=", "second :=", "= |count;"] {
            let got = server.hover(&typed, cursor);
            let want = fresh_server.hover(&fresh, cursor);

            assert_eq!((got.text, got.range), (want.text, want.range), "{cursor}");
        }

        assert_eq!(
            server.definition(&typed, "= |count;")[0].range,
            fresh_server.definition(&fresh, "= |count;")[0].range
        );
        assert_eq!(server.diagnostics(&typed), fresh_server.diagnostics(&fresh));
    }

    #[test]
    fn a_completion_item_carries_what_accepting_it_does() {
        let (mut server, main) = Setup::lean()
            .snippets()
            .open("sum :: (a: int) {}\nmain :: () { su }\n");
        let list = server.completion(&main, "su| }");

        list.check(&["sum"], &["a"]);

        let sum = list.item("sum");

        assert!(sum.snippet, "{sum:?}");
        assert_eq!(
            sum.replace.map(|range| range.start),
            Some(main.position("su }"))
        );
    }

    #[test]
    #[should_panic(expected = "expected: [\n    Has(\n        \"u8\",")]
    fn a_failed_check_shows_what_was_expected_and_where() {
        let (mut server, main) = Setup::lean().open(TEXT);

        server.hover(&main, "b :=").check(&[Expect::Has("u8")]);
    }
}
