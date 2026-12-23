//! The stretch of a source line a diagnostic prints: all of it when it fits, or else a window
//! around the marked span with an ellipsis at each cut end.

use std::borrow::Cow;

use super::width;

/// The widest a source line is drawn where there is no terminal to fit.
const DRAWN_WIDTH: usize = 120;

/// The widest a source line of a plain message is where there is no terminal to fit. Plain messages
/// go to logs, where nothing wraps, so this is past what anyone writes by hand: it is for generated
/// lines.
const PLAIN_WIDTH: usize = 200;

/// A window keeps at least this many columns however narrow the terminal is.
const MIN_WIDTH: usize = 20;

/// The columns left for a source line printed after `prefix` columns of `terminal`.
pub(super) fn budget(terminal: Option<usize>, prefix: usize, plain: bool) -> usize {
    match terminal {
        Some(width) => width.saturating_sub(prefix).max(MIN_WIDTH),
        None if plain => PLAIN_WIDTH,
        None => DRAWN_WIDTH,
    }
}

/// A line as printed, and where its columns went. Columns are terminal columns ([`width`]).
pub(super) struct Window<'a> {
    pub text: Cow<'a, str>,
    /// Columns a mark moves left.
    shift: usize,
    /// The column a mark ends at, at most, when the end of the line is cut.
    limit: Option<usize>,
}

impl<'a> Window<'a> {
    /// `line` in at most `width` columns, showing `span` (first column and the one after the
    /// last): centred on it, or from its start with `from_start`.
    pub(super) fn new(
        line: &'a str,
        span: (usize, usize),
        from_start: bool,
        width: usize,
        ellipsis: &str,
    ) -> Window<'a> {
        let count = width::text(line);

        if count <= width {
            return Window {
                text: Cow::Borrowed(line),
                shift: 0,
                limit: None,
            };
        }

        let chars: Vec<char> = line.chars().collect();
        // The column each character starts at, and the one after the last.
        let at: Vec<usize> = std::iter::once(0)
            .chain(chars.iter().scan(0, |column, &c| {
                *column += width::of(c);
                Some(*column)
            }))
            .collect();

        let cut = width::text(ellipsis);
        let (first, last) = (span.0.min(count), span.1.min(count));
        // Columns between two ellipses.
        let inner = width.saturating_sub(2 * cut).max(1);
        // The character a column is in, or the next one that begins.
        let index = |column: usize| at.partition_point(|&c| c < column).min(chars.len());
        let mut from = if from_start {
            declared_name(&chars[..index(first)]).map_or(first, |i| at[i])
        } else {
            first.saturating_sub(inner.saturating_sub(last - first) / 2)
        };

        // A window that reaches the end of the line needs no ellipsis there.
        if !from_start {
            from = from.min(count.saturating_sub(width.saturating_sub(cut)));
        }

        // Too little to cut at the front to be worth an ellipsis.
        if from <= cut {
            from = 0;
        }

        let begin = index(from);
        let from = at[begin];
        let lead = if from > 0 {
            cut
        } else {
            0
        };
        let (stop, cut_end) = if count - from <= width - lead {
            (chars.len(), false)
        } else {
            let room = from + width.saturating_sub(lead + cut).max(1);
            let stop = at.partition_point(|&c| c <= room) - 1;

            (stop.max(begin + 1), true)
        };
        let mut text = String::new();

        if lead > 0 {
            text.push_str(ellipsis);
        }

        text.extend(&chars[begin..stop]);

        if cut_end {
            text.push_str(ellipsis);
        }

        Window {
            text: Cow::Owned(text),
            shift: from - lead,
            limit: cut_end.then_some(lead + (at[stop] - from)),
        }
    }

    /// Where a mark over `start..end` goes, at least one column wide.
    pub(super) fn mark(&self, start: usize, end: usize) -> (usize, usize) {
        let a = start.saturating_sub(self.shift);
        let mut b = end.saturating_sub(self.shift);

        if let Some(limit) = self.limit {
            b = b.min(limit);
        }

        (a, b.max(a + 1))
    }
}

/// Where the name begins when `before` ends in `name ::`, as the text in front of a
/// declaration's header does.
fn declared_name(before: &[char]) -> Option<usize> {
    let trimmed = |chars: &[char]| {
        chars
            .iter()
            .rposition(|c| !c.is_whitespace())
            .map(|i| i + 1)
    };
    let end = trimmed(before)?;
    let name = before[..end].strip_suffix(&[':', ':'])?;
    let end = trimmed(name)?;
    let start = name[..end]
        .iter()
        .rposition(|c| !c.is_alphanumeric() && *c != '_')
        .map_or(0, |i| i + 1);

    (start < end).then_some(start)
}
