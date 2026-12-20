//! One editor reading of a text, shared by everything that reads the same version of it.
use std::sync::Arc;

use super::{FileId, IdeParse, parse_tokens_ide};
use crate::diagnostics::Diagnostic;
use crate::lexer::{Lexed, Tokens, lex_with_trivia};

/// A text lexed and parsed once for the editor. It answers what [`Lexed::new`],
/// [`parse_file_ide`](super::parse_file_ide) and `parse_file(..).is_ok()` each answer, from one
/// lex and one parse, so the features that read one version of a document share the work.
pub struct Syntax {
    /// The tokens as first lexed (without the end marker), the comments and the lexical errors:
    /// shared with the doc comment lookups of the same text (see [`crate::docs::share_lexed`]).
    pub lexed: Arc<Lexed>,
    /// The recovering parse of those tokens. Its tokens are the ones it read, a multiline
    /// literal rescanned where recovery did; its diagnostics are the syntax errors only.
    pub parse: IdeParse,
}

impl Syntax {
    pub fn new(file: FileId, text: &str) -> Self {
        let (tokens, comments, errors) = lex_with_trivia(file, text);
        let parse = parse_tokens_ide(file, text, tokens);
        // The parse changes its tokens only where it rescans a literal; otherwise they are the
        // lexing's, shared. A rescan happens only in broken text, which is lexed again for it.
        let tokens = if parse.rescans.is_empty() {
            parse.tokens.clone()
        } else {
            Arc::new(lex_with_trivia(file, text).0)
        };

        Self {
            lexed: Arc::new(Lexed {
                tokens: Tokens::new(tokens),
                comments,
                errors,
            }),
            parse,
        }
    }

    /// `Syntax::new(file, text)`, made from `old`, the syntax of `old_text`, when the lines the
    /// edit touched can be lexed alone (see [`crate::lexer::relex`]): the rest of the tokens and
    /// the comments are the old ones, moved. The same tokens as a lexing of the whole text.
    pub fn edited(file: FileId, text: &str, old: &Lexed, old_text: &str) -> Self {
        if old.errors.is_empty()
            && let Some((tokens, comments)) =
                crate::lexer::relex(file, old.tokens.list(), &old.comments, old_text, text)
        {
            let parse = parse_tokens_ide(file, text, tokens);

            // A parse that rescans a literal asks for the lexing of the whole text.
            if parse.rescans.is_empty() {
                return Self {
                    lexed: Arc::new(Lexed {
                        tokens: Tokens::new(parse.tokens.clone()),
                        comments,
                        errors: Vec::new(),
                    }),
                    parse,
                };
            }
        }

        Self::new(file, text)
    }

    /// Whether the strict parser (`parse_file`) accepts the text.
    pub fn strict(&self) -> bool {
        self.lexed.errors.is_empty() && self.parse.strict
    }

    /// `parse_file_ide`'s diagnostics: the lexical errors a rescan did not disprove, then the
    /// syntax errors.
    pub fn diagnostics(&self) -> impl Iterator<Item = &Diagnostic> {
        self.lexed
            .errors
            .iter()
            .filter(|d| !self.parse.recovered_literal_at(d.span.start))
            .chain(&self.parse.diagnostics)
    }
}
