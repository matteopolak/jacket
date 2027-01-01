//! Where what was just parsed ends.

use super::{P, Parser, Span, Tok};

impl Parser<'_> {
    /// From `start` to where the statement just parsed ends as written: before the `;` that
    /// ends it, for every kind of statement.
    pub(super) fn written_to(&self, start: Span) -> Span {
        let semi = self.pos.saturating_sub(1);
        let mut last = semi;

        while self.toks[last].tok == Tok::Punct(P::Semi)
            && self.toks[last - 1].span.end > start.start
        {
            last -= 1;
        }

        if last == semi {
            return start.to(self.prev_span());
        }

        let mut written = start.to(self.toks[last].span);

        // A statement ending in another one ends where that one does: a constant's value may
        // be left for later, without tokens of its own.
        if self.last_stmt.file == start.file && self.last_stmt.end <= self.toks[semi].span.start {
            written.end = written.end.max(self.last_stmt.end);
        }

        written
    }

    /// The previous token's span; after an unclosed block recovered here, reaching to the
    /// block's end, so a node ending with the block covers it.
    pub(super) fn prev_span(&self) -> Span {
        let span = self.toks[self.pos.saturating_sub(1)].span;

        match self.unclosed_end {
            Some((pos, end)) if pos == self.pos && end > span.end => Span {
                end,
                ..span
            },
            _ => span,
        }
    }
}
