//! `banner_comment`: a comment made only of rule characters, used to fence off a section.
//!
//! ```jai
//! // ---------------------------------
//! // Names
//! // ---------------------------------
//! ```
//!
//! Write the section name as one plain `// Names` line, or move the section into its own file.
//! A rule line hides the real comment in the noise and invites a matching rule at every
//! heading. Reports each comment whose text is three or more of `-`, `=`, `*`, `#`, `~` or `_`
//! and nothing else, line or block. Generated files are skipped. `--fix` removes the line (a name
//! on a line of its own stays).
use jaic::lexer::CommentKind;

use crate::syntax::Cx;
use crate::{Edit, Finding, Fix};

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo = super::RuleInfo {
    name: "banner_comment",
    check,
    scope: super::Scope::Procedure,
};

pub(crate) fn check(cx: &Cx, out: &mut Vec<Finding>) {
    if cx.generated() {
        return;
    }

    for c in cx.comments {
        if c.kind == CommentKind::Block && !c.terminated {
            continue;
        }

        if !is_rule(c.body(cx.text)) {
            continue;
        }

        let edit = removal(cx.text, c.span.start as usize, c.span.end as usize);

        out.push(Finding {
            secondary: Vec::new(),
            start: c.span.start as usize,
            end: c.span.end as usize,
            message: "this comment is only a line of rule characters".into(),
            label: None,
            help: Some(
                "drop the line, and name the section in one plain `//` line if it needs a name; a long section can move to its own file"
                    .into(),
            ),
            fix: Some(Fix {
                title: "remove the comment".into(),
                edits: vec![edit],
                machine_applicable: true,
            }),
            strict: false,
        });
    }
}

/// Takes the comment at `start..end` out of `text`: its whole line when it stands alone, else only the comment, with
/// one space left where the code on both sides needs it.
fn removal(text: &str, start: usize, end: usize) -> Edit {
    let blank = [' ', '\t', '\r'];
    let line = jaic::source::line_start(text, start);
    let line_end = text[end..].find('\n').map_or(text.len(), |n| end + n);
    let before = text[line..start].trim_end_matches(blank);
    let after = text[end..line_end].trim_start_matches(blank);
    let from = line + before.len();
    let to = line_end - after.len();

    let (start, end, space) = match (before.is_empty(), after.is_empty()) {
        (true, true) => (line, (line_end + 1).min(text.len()), false),
        (true, false) => (start, to, false),
        // The line keeps its own ending.
        (false, true) => (
            from,
            end + text[end..line_end].trim_end_matches('\r').len(),
            false,
        ),
        (false, false) => (from, to, !after.starts_with([';', ',', ')', ']'])),
    };

    Edit {
        start,
        end,
        text: if space {
            " ".into()
        } else {
            String::new()
        },
    }
}

/// Three or more rule characters, with nothing else but spaces around them.
fn is_rule(body: &str) -> bool {
    let body = body.trim();
    body.chars().count() >= 3 && body.chars().all(|c| "-=*#~_".contains(c))
}
