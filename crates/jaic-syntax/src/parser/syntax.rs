//! One editor reading of a text, shared by everything that reads the same version of it.
use std::sync::Arc;

use super::{FileId, Tree, parse_tokens_ide};
use crate::ast::File;
use crate::diagnostics::Diagnostic;
use crate::lexer::{Lexed, TokenList, Tokens, lex_with_trivia};

/// A text lexed and parsed once for the editor. It answers what [`Lexed::new`],
/// [`parse_file_ide`](super::parse_file_ide) and `parse_file(..).is_ok()` each answer, from one
/// lex and one parse, so the features that read one version of a document share the work.
pub struct Syntax {
    /// The tokens as first lexed (without the end marker), the comments and the lexical errors:
    /// shared with the doc comment lookups of the same text (see [`crate::docs::share_lexed`]).
    pub lexed: Arc<Lexed>,
    /// The recovering parse of those tokens. Its tokens are the ones it read, a multiline
    /// literal rescanned where recovery did; its diagnostics are the syntax errors only.
    pub parse: Parsed,
    file: FileId,
}

/// The parse of a [`Syntax`]: the tree as separately shared items, and what else the parse found.
pub struct Parsed {
    /// The top-level items. An edit makes a tree that shares the items it did not touch with the
    /// one before it.
    pub tree: Arc<Tree>,
    /// Shared, so what keeps them beside the tree (an editor's analysis) takes no copy.
    pub tokens: Arc<TokenList>,
    pub diagnostics: Vec<Diagnostic>,
    /// Where each rescan of a multiline literal began; the rescan reports its own lexical errors.
    pub rescans: Vec<u32>,
    /// The strict parser read the tokens: no recovery was needed.
    pub strict: bool,
}

impl Parsed {
    /// See [`IdeParse::recovered_literal_at`](super::IdeParse::recovered_literal_at).
    pub fn recovered_literal_at(&self, byte: u32) -> bool {
        super::ide::recovered_literal_at(&self.rescans, &self.tokens, byte)
    }
}

/// What an edit of the text of a [`Syntax`] starts from: its lexing and its tree.
#[derive(Clone)]
pub struct Basis {
    lexed: Arc<Lexed>,
    tree: Arc<Tree>,
}

impl Basis {
    /// The lexing of the text the basis is of.
    pub fn lexed(&self) -> &Lexed {
        &self.lexed
    }
}

impl Syntax {
    pub fn new(file: FileId, text: &str) -> Self {
        let (tokens, comments, errors) = lex_with_trivia(file, text);
        let built = Tree::build(file, text, tokens, None).expect("a whole read keeps no items");

        Self::from_built(file, text, built, comments, errors)
    }

    fn from_built(
        file: FileId,
        text: &str,
        built: super::items::Built,
        comments: Vec<crate::lexer::Comment>,
        errors: Vec<Diagnostic>,
    ) -> Self {
        let strict = built.rescans.is_empty() && built.tree.clean();
        let tokens = Arc::new(built.tokens);
        // The parse changes its tokens only where it rescans a literal; otherwise they are the
        // lexing's, shared. A rescan happens only in broken text, which is lexed again for it.
        let lexed_tokens = if built.rescans.is_empty() {
            tokens.clone()
        } else {
            Arc::new(lex_with_trivia(file, text).0)
        };

        Self {
            lexed: Arc::new(Lexed {
                tokens: Tokens::new(lexed_tokens),
                comments,
                errors,
            }),
            parse: Parsed {
                tree: Arc::new(built.tree),
                tokens,
                diagnostics: built.diagnostics,
                rescans: built.rescans,
                strict,
            },
            file,
        }
    }

    /// The items that hold the bytes `start..=end` of `text` as one tree whose spans are the
    /// text's, for a reader that works on one place of the file (a cursor, a selection) and
    /// wants its statements in the document's positions. Only those items are read from the
    /// tokens, not the file; the tokens are copied. `text` is the text the syntax was made from.
    ///
    /// When the parse scanned a multiline literal again its items were read from tokens that
    /// are not the lexing's, and no item can be read alone as it was: the whole file is read
    /// from the lexing instead, which holds the statements asked for and the others.
    ///
    /// ```
    /// # use jaic_syntax::parser::Syntax;
    /// # use jaic_syntax::source::FileId;
    /// let text = "a :: 1;\nb :: 22;\nc :: 3;\n";
    /// let syntax = Syntax::new(FileId(0), text);
    /// let item = syntax.items_file(text, 9, 9);
    ///
    /// assert_eq!(item.stmts.len(), 1);
    /// assert_eq!((item.stmts[0].span.start, item.stmts[0].span.end), (8, 15));
    /// ```
    pub fn items_file(&self, text: &str, start: usize, end: usize) -> File {
        if self.parse.tree.rescanned() {
            let tokens = self.lexed.tokens.list().clone();

            return parse_tokens_ide(self.file, text, tokens).file;
        }

        self.parse
            .tree
            .read_range(self.file, text, &self.parse.tokens, (start, end))
    }

    /// What an edit of this syntax's text is made from (`Syntax::edited`).
    pub fn basis(&self) -> Basis {
        Basis {
            lexed: self.lexed.clone(),
            tree: self.parse.tree.clone(),
        }
    }

    /// `Syntax::new(file, text)`, made from `old`, the basis of the syntax of `old_text`, when
    /// the lines the edit touched can be lexed alone (see [`crate::lexer::relex`]): the rest of
    /// the tokens and the comments are the old ones, moved, and the items the edit did not touch
    /// are the old ones, shared. The same tokens and tree as a lexing and parse of the whole text.
    pub fn edited(file: FileId, text: &str, old: &Basis, old_text: &str) -> Self {
        if old.lexed.errors.is_empty()
            && !old.tree.rescanned()
            && let Some(relexed) = crate::lexer::relex(
                file,
                old.lexed.tokens.list(),
                &old.lexed.comments,
                old_text,
                text,
            )
            && let Some(built) = Tree::build(
                file,
                text,
                relexed.tokens,
                Some((&old.tree, relexed.splice)),
            )
        {
            return Self::from_built(file, text, built, relexed.comments, Vec::new());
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

    /// Why this syntax is not that of the same text made whole (`None` when it is): the lexing
    /// and the tree.
    pub fn difference(&self, whole: &Syntax) -> Option<String> {
        self.lexed
            .difference(&whole.lexed)
            .or_else(|| self.parse.tree.difference(&whole.parse.tree))
            .or_else(|| {
                let same = self.parse.diagnostics.len() == whole.parse.diagnostics.len()
                    && self
                        .parse
                        .diagnostics
                        .iter()
                        .zip(&whole.parse.diagnostics)
                        .all(|(a, b)| a.span == b.span && a.message == b.message);

                (!same).then(|| "the syntax errors differ".into())
            })
    }
}
