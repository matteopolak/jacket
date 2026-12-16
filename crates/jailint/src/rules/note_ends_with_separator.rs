//! `note_ends_with_separator`: a note whose text ends with `,` or `;`.
//!
//! ```jai
//! limit := 10 @tag;
//! ```
//!
//! A note's text runs to the next whitespace, so a `,` or `;` written right after it is part of
//! the note (`tag;`) and no longer ends the list or the statement. Put a space before the
//! punctuation (`@tag ;`) to end the note, or leave the punctuation off when it was not meant.
//!
//! Fires on a plain note (not a quoted `@"..."` one) whose text ends with `,` or `;`. Generated
//! files are skipped. The editor offers the space; `--fix` leaves it, since a note such as
//! `@Slider,` may be written that way on purpose.
use jaic::lexer::Tok;
use jaic::source::Span;

use super::suggesting;
use crate::syntax::Cx;
use crate::{Edit, Finding};

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo = super::RuleInfo {
    name: "note_ends_with_separator",
    category: crate::config::Category::Suspicious,
    summary: "a note whose text ends with `,` or `;`, which was probably meant to end the list or statement",
    check,
    scope: super::Scope::Procedure,
    fades: false,
};

pub(crate) fn check(cx: &Cx, out: &mut Vec<Finding>) {
    if cx.generated() {
        return;
    }

    for t in cx.tokens {
        let Tok::Note(text) = t.tok else {
            continue;
        };
        let text = cx.tokens.literals().note(text);
        let Some(last) = text.chars().last().filter(|c| matches!(c, ',' | ';')) else {
            continue;
        };
        let end = t.span.end as usize;

        // A quoted note `@"..."` is written differently from its text; its last byte is a quote.
        if cx.src(t.span) != format!("@{text}") {
            continue;
        }

        out.push(suggesting(
            Span::new(cx.file, t.span.start as usize, t.span.end as usize),
            format!("`{last}` is part of the note `@{text}`"),
            format!("put a space before the `{last}` to end the note there"),
            "put a space before the punctuation",
            vec![Edit {
                start: end - 1,
                end: end - 1,
                text: " ".into(),
            }],
        ));
    }
}
