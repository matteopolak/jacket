//! The suggestion for a declaration written with its type first.
use super::Parser;
use crate::lexer::{P, Tok, Token};
use crate::source::{Applicability, Suggestion};

impl Parser<'_> {
    /// `int x = 5;` or `int x;`, a declaration with the type first: the suggestion that writes it
    /// as `x: int = 5;`.
    pub(super) fn type_first_declaration(&self) -> Option<Suggestion> {
        let before = self.pos.checked_sub(2).map(|i| &self.toks[i].tok);

        if !matches!(
            before,
            None | Some(Tok::Punct(P::Semi | P::LBrace | P::RBrace))
        ) || self.newline_before()
        {
            return None;
        }

        let (ty, name) = (&self.toks[self.pos - 1], &self.toks[self.pos]);
        let after = &self.toks.get(self.pos + 1)?.tok;

        if !matches!((&ty.tok, &name.tok), (Tok::Ident(_), Tok::Ident(_)))
            || !matches!(after, Tok::Punct(P::Eq | P::Semi))
        {
            return None;
        }

        let text = |t: &Token| self.src.get(t.span.start as usize..t.span.end as usize);
        let written = format!("{}: {}", text(name)?, text(ty)?);
        // The whole statement, value included, for the message.
        let end = self.toks[self.pos..]
            .iter()
            .find(|t| matches!(t.tok, Tok::Punct(P::Semi)))?;
        let value = self
            .src
            .get(name.span.end as usize..end.span.start as usize)?;
        let statement = format!("{written}{};", value.trim_end());

        Some(Suggestion::replace(
            format!("the name comes first: `{statement}`"),
            ty.span.to(name.span),
            written,
            Applicability::MaybeIncorrect,
        ))
    }
}
