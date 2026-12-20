//! How `jacket dep` looks: the header, labelled rows and verdict of `jacket build`'s summary,
//! built by `jaic::progress::view` so both paint, colour and choose glyphs alike.
//!
//! ```text
//! ❯ library  someone/library
//!   version    v1.2.1  ^1.2.1
//!   commit     233e2c4
//!   path       modules/library
//!   held back  v1.3.0 · published 20 h ago, waits 4d 2h 11m
//!              min-release-age 3d + up to 2d of jitter
//! ✓ added library
//! ```
//!
//! Results go to standard output, coloured by that stream's terminal; `error:` and `warning:`
//! lines go to standard error in the colours of every other command ([`Style`]).
use jaic::progress::Look;
use jaic::progress::view::{Glyph, NARROW};

use super::policy;
use crate::style::Style;

/// How the output of one `jacket dep` command is painted and spelled.
#[derive(Clone, Copy)]
pub struct View {
    /// Result lines, for standard output.
    look: Look,
    /// `error:` and `warning:` lines, for standard error.
    style: Style,
}

/// A release that exists but is not used yet because the release-age policy says it is too new.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
    /// The dependency the release belongs to.
    pub name: String,
    pub tag: String,
    /// Seconds since it was published.
    pub age: i64,
    /// Seconds it must be old, jitter included.
    pub required: i64,
    /// The policy's `min-release-age`, as written (`3d`).
    pub min_age: String,
    /// The policy's jitter, as written (`2d`), when there is one.
    pub jitter: Option<String>,
}

impl Held {
    /// The row that names the release, and a second row for the policy when jitter changes the
    /// wait. `label` is the row's label, `width` the column labels pad to.
    ///
    /// ```
    /// use jacket_dep::dep::view::{Held, View};
    /// let held = Held {
    ///     name: "library".into(),
    ///     tag: "v1.3.0".into(),
    ///     age: 20 * 3600,
    ///     required: 4 * 86_400 + 2 * 3600 + 11 * 60,
    ///     min_age: "3d".into(),
    ///     jitter: Some("2d".into()),
    /// };
    /// assert_eq!(
    ///     held.lines(View::plain(), "held back", 10),
    ///     [
    ///         "  held back  v1.3.0 . published 20 h ago, waits 4d 2h 11m",
    ///         "             min-release-age 3d + up to 2d of jitter",
    ///     ]
    /// );
    /// ```
    pub fn lines(&self, view: View, label: &str, width: usize) -> Vec<String> {
        let look = view.look;
        let published = format!("published {}", policy::short_ago(self.age));
        let (detail, policy_row) = match &self.jitter {
            Some(jitter) => (
                format!("{published}, waits {}", policy::span(self.required)),
                Some(format!(
                    "min-release-age {} + up to {jitter} of jitter",
                    self.min_age
                )),
            ),
            None => (
                format!("{published}, min-release-age {}", self.min_age),
                None,
            ),
        };
        let dot = look.dim(look.glyph(Glyph::Dot));
        let mut lines = vec![look.row(
            label,
            &format!("{} {dot} {}", look.yellow(&self.tag), look.dim(&detail)),
            width,
        )];

        if let Some(policy_row) = policy_row {
            lines.push(look.row("", &look.dim(&policy_row), width));
        }

        lines
    }
}

impl View {
    /// The look of this process's standard output and standard error.
    pub fn stdout() -> View {
        let out = Style::stdout();

        View {
            look: out.stdout_look(),
            style: Style::stderr(),
        }
    }

    /// No colour and ASCII glyphs, for output nobody reads.
    pub fn plain() -> View {
        View::with(Look::new(false, false), Style::colored(false))
    }

    /// A view with the look and style given.
    pub fn with(look: Look, style: Style) -> View {
        View {
            look,
            style,
        }
    }

    /// The first line: bold `❯ name`, then dim `meta`.
    pub fn header(self, name: &str, meta: &str) -> String {
        self.look.header(name, meta)
    }

    /// A row indented two spaces, the dim `label` padded to `width`.
    pub fn row(self, label: &str, value: &str, width: usize) -> String {
        self.look.row(label, value, width)
    }

    /// A row of the narrow label column.
    pub fn info(self, label: &str, value: &str) -> String {
        self.look.row(label, value, NARROW)
    }

    /// A success verdict.
    pub fn ok(self, text: &str) -> String {
        self.look.ok(text, 0)
    }

    pub fn dim(self, text: &str) -> String {
        self.look.dim(text)
    }

    pub fn bold(self, text: &str) -> String {
        self.look.bold(text)
    }

    pub fn green(self, text: &str) -> String {
        self.look.green(text)
    }

    pub fn yellow(self, text: &str) -> String {
        self.look.yellow(text)
    }

    /// `a · b`, with the separator dim.
    pub fn joined(self, parts: &[String]) -> String {
        self.look.joined(parts)
    }

    /// The glyph in this view's alphabet.
    pub fn glyph(self, glyph: Glyph) -> &'static str {
        self.look.glyph(glyph)
    }

    /// `warning: text`, as every command prints it.
    pub fn warning(self, text: &str) -> String {
        self.style.warning(text)
    }

    /// `error: text` with its `note:` lines under it, as every command prints it.
    pub fn error(self, message: &str, notes: &[String]) -> String {
        self.with_notes(self.style.error(message), notes)
    }

    /// `warning: text` with its `note:` lines under it.
    pub fn warning_with(self, message: &str, notes: &[String]) -> String {
        self.with_notes(self.style.warning(message), notes)
    }

    fn with_notes(self, mut out: String, notes: &[String]) -> String {
        for note in notes {
            let mut lines = note.lines();

            out.push('\n');
            out.push_str(&self.style.tagged("note", lines.next().unwrap_or("")));

            for rest in lines {
                out.push_str("\n      ");
                out.push_str(rest);
            }
        }

        out
    }
}

/// Pads `cells` to the widest of each column (counted in characters) and joins them with two
/// spaces, dropping trailing blanks. The first row is the muted header.
///
/// ```
/// use jacket_dep::dep::view::{View, table};
/// let rows = vec![
///     vec!["name".to_string(), "asked".to_string()],
///     vec!["library".to_string(), "^1.2.1".to_string()],
/// ];
/// assert_eq!(
///     table(View::plain(), &rows, |_, _, cell| cell.to_string()),
///     ["  name     asked", "  library  ^1.2.1"]
/// );
/// ```
pub fn table(
    view: View,
    rows: &[Vec<String>],
    paint: impl Fn(View, usize, &str) -> String,
) -> Vec<String> {
    let columns = rows.first().map_or(0, Vec::len);
    let widths: Vec<usize> = (0..columns)
        .map(|c| rows.iter().map(|r| r[c].chars().count()).max().unwrap_or(0))
        .collect();

    rows.iter()
        .enumerate()
        .map(|(n, row)| {
            let last = row.iter().rposition(|cell| !cell.is_empty()).unwrap_or(0);
            let cells: Vec<String> = row
                .iter()
                .zip(&widths)
                .enumerate()
                .take(last + 1)
                .map(|(c, (cell, w))| {
                    let pad = " ".repeat(w - cell.chars().count());
                    let text = if n == 0 {
                        view.dim(cell)
                    } else {
                        paint(view, c, cell)
                    };

                    if c == last {
                        text
                    } else {
                        format!("{text}{pad}")
                    }
                })
                .collect();

            format!("  {}", cells.join("  "))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(jitter: Option<&str>) -> Held {
        Held {
            name: "library".into(),
            tag: "v1.3.0".into(),
            age: 20 * 3600,
            required: 4 * 86_400 + 2 * 3600 + 11 * 60,
            min_age: "3d".into(),
            jitter: jitter.map(String::from),
        }
    }

    fn view(color: bool, unicode: bool) -> View {
        View::with(Look::new(color, unicode), Style::colored(color))
    }

    #[test]
    fn a_held_back_release_is_one_muted_row_and_a_policy_row_when_jitter_applies() {
        assert_eq!(
            held(Some("2d")).lines(view(false, true), "held back", NARROW),
            [
                "  held back  v1.3.0 · published 20 h ago, waits 4d 2h 11m",
                "             min-release-age 3d + up to 2d of jitter",
            ]
        );
        assert_eq!(
            held(None).lines(view(false, false), "held back", NARROW),
            ["  held back  v1.3.0 . published 20 h ago, min-release-age 3d"]
        );
    }

    #[test]
    fn a_held_back_release_is_yellow_with_muted_detail_in_colour() {
        assert_eq!(
            held(None).lines(view(true, true), "held back", NARROW),
            [
                "  \x1b[2mheld back \x1b[0m \x1b[33mv1.3.0\x1b[0m \x1b[2m·\x1b[0m \x1b[2mpublished 20 h ago, min-release-age 3d\x1b[0m"
            ]
        );
    }

    #[test]
    fn colour_off_has_no_control_codes() {
        for unicode in [true, false] {
            let view = view(false, unicode);
            let text = [
                view.header("library", "someone/library"),
                view.info("version", "v1.2.1"),
                view.ok("added library"),
                view.warning("w"),
                view.error("e", &["n\nmore".to_string()]),
            ]
            .join("\n");

            assert!(!text.contains('\x1b'), "{text}");
        }
    }

    #[test]
    fn the_header_and_verdict_match_the_build_summary() {
        assert_eq!(
            view(false, true).header("library", "someone/library"),
            "❯ library  someone/library"
        );
        assert_eq!(view(false, false).ok("added library"), "+ added library");
        assert_eq!(
            view(true, true).ok("added library"),
            "\x1b[32m✓\x1b[0m added library"
        );
    }

    #[test]
    fn errors_keep_their_notes_under_the_message() {
        assert_eq!(
            view(false, false).error("bad", &["first\nsecond".to_string()]),
            "error: bad\nnote: first\n      second"
        );
        assert_eq!(
            view(true, false).error("bad", &["first".to_string()]),
            "\x1b[1;31merror:\x1b[0m bad\n\x1b[1;36mnote:\x1b[0m first"
        );
    }

    #[test]
    fn a_table_aligns_columns_under_a_muted_header_and_drops_trailing_blanks() {
        let rows = vec![
            vec!["name".to_string(), "newer".to_string()],
            vec!["library".to_string(), String::new()],
            vec!["x".to_string(), "v2".to_string()],
        ];

        assert_eq!(
            table(view(false, true), &rows, |_, _, cell| cell.to_string()),
            ["  name     newer", "  library", "  x        v2"]
        );
        assert_eq!(
            table(view(true, true), &rows, |view, c, cell| if c == 0 {
                view.bold(cell)
            } else {
                cell.to_string()
            })[2],
            "  \x1b[1mx\x1b[0m        v2"
        );
    }
}
