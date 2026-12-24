//! The hint for a pointer type written the way some languages spell it, `^Thing`.
use super::Parser;
use crate::diagnostics::Diagnostic;
use crate::lexer::{P, Tok};

impl Parser<'_> {
    /// `error` with a hint when it says an expression was expected at the `^` of `^Thing`.
    pub(super) fn caret_pointer_hint(&self, what: &str, error: Diagnostic) -> Diagnostic {
        let caret = what == "expression"
            && matches!(self.tok(), Tok::Punct(P::Caret))
            && matches!(self.tok_at(1), Tok::Ident(_));

        if caret {
            error.with_help("a pointer type is written `*Thing`")
        } else {
            error
        }
    }
}
