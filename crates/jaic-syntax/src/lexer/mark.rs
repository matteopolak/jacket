//! Where a lazily lexed file can go back to: just after each `{`, to step over its body. Also
//! the values it steps over.
use super::punct::P;
use super::scan::Lexer;
use super::{Tok, Token};

/// How many of the innermost entries of `braces` a [`Mark`] keeps: the most `}` that can
/// be lexed after a `{` for the lexer to go back to it.
pub(super) const MARK_DEPTH: usize = 8;

/// The state of the lexer just after a `{`.
#[derive(Clone, Copy)]
pub(super) struct Mark {
    /// The index of the `{` in `out`.
    pub(super) tok: usize,
    pub(super) at: usize,
    /// How long `braces` was, and its last `MARK_DEPTH` entries (the rest of it cannot change
    /// in `MARK_DEPTH` `}`).
    pub(super) braces: usize,
    pub(super) top: [bool; MARK_DEPTH],
    pub(super) opaque_braces: usize,
    pub(super) last_if: usize,
    /// How many literal values existed (`Literals::lens`).
    pub(super) lits: super::LiteralLens,
}

impl Lexer<'_> {
    /// Remembers the state after the `{` that `out` ends with, unless `track_brace` went on to
    /// step over its block.
    pub(super) fn mark_brace(&mut self) {
        let Some(tok) = self.out.len().checked_sub(1) else {
            return;
        };

        if self.out[tok].tok != Tok::Punct(P::LBrace) {
            return;
        }

        let mut top = [false; MARK_DEPTH];
        let kept = self.braces.len().min(MARK_DEPTH);

        top[..kept].copy_from_slice(&self.braces[self.braces.len() - kept..]);
        self.marks.push(Mark {
            tok,
            at: self.at,
            braces: self.braces.len(),
            top,
            opaque_braces: self.opaque_braces,
            last_if: self.last_if,
            lits: self.lits.lens(),
        });
    }

    /// Goes back to just after the `{` at `out[tok]`, dropping the tokens after it, and steps
    /// over its body to the matching `}`, which becomes the next token. False, with nothing
    /// changed, when the lexer cannot go back there (no mark, or more than `MARK_DEPTH`
    /// `}` were made after it) or the body does not end where a scan can tell.
    pub(super) fn skip_body_at(&mut self, tok: usize, reject: &[&str]) -> bool {
        let Some(index) = self.marks.iter().rposition(|m| m.tok == tok) else {
            return false;
        };
        let mark = self.marks[index];

        // Each `}` made since can have taken one entry off `braces`: the mark keeps enough of
        // them for `MARK_DEPTH`.
        let closes = self.out[tok + 1..]
            .iter()
            .filter(|t| t.tok == Tok::Punct(P::RBrace))
            .count();

        if closes > MARK_DEPTH {
            return false;
        }

        let Some(end) = super::skip::skip_body(self.src, mark.at, reject) else {
            return false;
        };

        self.out.truncate(tok + 1);
        self.lits.truncate(mark.lits);
        self.marks.truncate(index);

        let kept = mark.braces.min(MARK_DEPTH);

        self.braces.truncate(mark.braces - kept);
        self.braces.extend_from_slice(&mark.top[..kept]);
        self.opaque_braces = mark.opaque_braces;
        self.last_if = mark.last_if;
        self.chain = super::platform_skip::Chain::None;
        self.at = end.close + 1;
        self.newline = end.newline;
        self.push(Tok::Punct(P::RBrace), end.close);
        self.track_brace(P::RBrace);

        true
    }

    /// With the `::` just lexed the last token: steps over the value after it, up to the token
    /// that ends it, which is not made (`skip::skip_value`), or for an aggregate through its `}`,
    /// which is. `None`, with nothing changed, when
    /// the last token is not a `::` or the value is not one a scan can find the end of.
    pub(super) fn skip_value_after_colons(
        &mut self,
        aggregate: bool,
        reject: &[&str],
        suffix: &[&str],
    ) -> Option<super::skip::ValueEnd> {
        if self.out.last().map(|t| &t.tok) != Some(&Tok::Punct(P::ColonColon)) {
            return None;
        }

        if self.at == self.no_skip_at {
            return None;
        }

        let end = super::skip::skip_value(self.src, self.at, aggregate, reject, suffix)?;

        self.at = end.end;

        // An aggregate's `}` is the last token of the value, as the token scan has it. The `{`
        // it closes was not made, so the braces `track_brace` follows are not told of it.
        if aggregate {
            self.newline = end.close_newline;
            self.push(Tok::Punct(P::RBrace), end.end - 1);
        }

        Some(end)
    }

    /// Steps over what is left of the value whose first tokens are `made`, the last ones lexed,
    /// up to the `;` that ends it, which is not made: where the value ends. `None`, with nothing
    /// changed, when that is not one a scan can find (`skip::skip_rest_of_value`).
    pub(super) fn skip_rest_of_value(
        &mut self,
        made: &[Token],
        depth: usize,
        reject: &[&str],
        suffix: &[&str],
    ) -> Option<usize> {
        self.at = super::skip::skip_rest_of_value(self.src, self.at, depth, reject, suffix)?;

        // `track_brace` follows the braces of the tokens made, whose `}` are stepped over.
        let count = |p| made.iter().filter(|t| t.tok == Tok::Punct(p)).count();
        let open = count(P::LBrace) + count(P::DotBrace) - count(P::RBrace);

        for _ in 0..open {
            self.track_brace(P::RBrace);
        }

        self.chain = super::platform_skip::Chain::None;

        Some(self.at)
    }
}
