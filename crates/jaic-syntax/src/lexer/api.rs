//! The lexing entry points, comments and bracket matching.
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use super::scan::Lexer;
use super::{Literals, Tok, Token, TokenList};
use crate::diagnostics::Diagnostic;
use crate::source::{FileId, Span};

/// How many tokens to make room for in `text`: Jai source averages four to five bytes per token and dense generated code three.
/// Reserving once (virtual memory the pages of which are untouched until used) avoids the vector
/// doubling, which copies a block of 10 MiB or more for a large file.
fn expected_tokens(text: &str) -> usize {
    text.len() / 3 + 16
}

/// The bytes of text [`lex`] and [`lex_with_trivia`] have been given, on every thread. A compile
/// reads each of a program's own files through one of the two, once, so a count that goes up
/// when a compile is asked for more (lints, say) means a file was lexed again.
static LEXED_BYTES: AtomicU64 = AtomicU64::new(0);

/// See `LEXED_BYTES`.
pub fn lexed_bytes() -> u64 {
    LEXED_BYTES.load(Ordering::Relaxed)
}

/// Splits `text` into tokens, ending with [`Tok::Eof`]. Stops at the first lexical error.
pub fn lex(file: FileId, text: &str) -> Result<TokenList, Diagnostic> {
    LEXED_BYTES.fetch_add(text.len() as u64, Ordering::Relaxed);

    let mut lx = Lexer::new(file, text, expected_tokens(text));

    lx.run()?;
    Ok(lx.finish())
}

/// `lex` for text a program produced at compile time, which can be of any size. `stop` is asked
/// once every [`STOP_POLL_TOKENS`] tokens, and a `true` ends the lexing early: the result is
/// `Ok(None)`. Costs a counter decrement per token.
pub fn lex_stoppable(
    file: FileId,
    text: &str,
    stop: &mut dyn FnMut() -> bool,
) -> Result<Option<TokenList>, Diagnostic> {
    let mut lx = Lexer::new(file, text, expected_tokens(text));

    lx.set_stop(stop);
    lx.run()?;
    Ok((!lx.stopped).then(|| lx.finish()))
}

/// The platform a library file is read for. File-level `#if` conditions made only of `OS` and
/// `CPU` tests against it are decided while lexing, and the body of a branch they rule out is
/// stepped over byte by byte instead of becoming tokens. The `{` and `}` stay, so the parser
/// sees an empty branch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PlatformTarget {
    /// A member name of [`OS_TAGS`].
    pub os: &'static str,
    /// A member name of [`CPU_TAGS`].
    pub cpu: &'static str,
    /// A member name of [`ARCHITECTURE_TAGS`].
    pub architecture: &'static str,
}

/// The `Operating_System_Tag` members of `stdlib/prelude/platform.jai`.
pub const OS_TAGS: &[&str] = &[
    "NONE",
    "KRAMPOS",
    "WINDOWS",
    "LINUX",
    "ANDROID",
    "IOS",
    "MACOS",
    "NN_SWITCH",
    "PS4",
    "PS5",
    "XBOX",
    "WASM",
    "NN_SWITCH2",
];

/// The `CPU_Tag` members of `stdlib/prelude/platform.jai`.
pub const CPU_TAGS: &[&str] = &["UNINITIALIZED", "KRAMPU", "CUSTOM", "X64", "ARM64"];

/// The `Architecture` members of `stdlib/prelude/platform.jai`.
pub const ARCHITECTURE_TAGS: &[&str] = &[
    "X64",
    "ARM64",
    "X86",
    "ARM",
    "S390X",
    "POWERPC64",
    "WASM32",
    "WASM64",
    "AVR",
];

impl PlatformTarget {
    /// Whether `subject == .tag` (or `!=` when `equal` is false) holds, for `subject` `OS`,
    /// `CPU` or `ARCHITECTURE`. `None` for any other subject, and for a tag the prelude does not name, which type
    /// checking reports.
    pub fn compare(self, subject: &str, tag: &str, equal: bool) -> Option<bool> {
        let (chosen, tags) = match subject {
            "OS" => (self.os, OS_TAGS),
            "CPU" => (self.cpu, CPU_TAGS),
            "ARCHITECTURE" => (self.architecture, ARCHITECTURE_TAGS),
            _ => return None,
        };
        tags.contains(&tag).then(|| (tag == chosen) == equal)
    }
}

/// `lex`, for a library file (see [`PlatformTarget`]). A dead branch is not checked for lexical
/// errors, so use it only for files the project ships and tests on every platform.
pub fn lex_for_target(
    file: FileId,
    text: &str,
    target: PlatformTarget,
) -> Result<TokenList, Diagnostic> {
    let mut lx = Lexer::new(file, text, expected_tokens(text));

    lx.platform = Some(target);
    lx.run()?;
    Ok(lx.finish())
}

/// `lex` of `text[range]`, a run of whole tokens that lexing all of `text` made, the first of
/// them `newline_before` as `newline` says: the same tokens, without lexing the rest. No
/// file-level `#if` is decided (see [`PlatformTarget`]), so `range` must hold none, as a
/// procedure body or a constant's value does not.
pub(crate) fn lex_within(
    file: FileId,
    text: &str,
    range: std::ops::Range<usize>,
    newline: bool,
    mut into: Vec<Token>,
) -> Result<TokenList, Diagnostic> {
    into.reserve(expected_tokens(&text[range.clone()]));
    let mut lx = Lexer::within(file, text, range, 0);

    lx.out = into;
    lx.newline = newline;
    lx.run()?;
    Ok(lx.finish())
}

/// Editor-only lexing. Retain good tokens, report lexical errors, and restart after
/// the malformed literal's line. Offsets always refer to the original UTF-8 text.
pub fn lex_ide(file: FileId, text: &str) -> (TokenList, Vec<Diagnostic>) {
    let mut lx = Lexer::new(file, text, expected_tokens(text));
    let errors = lx.recover();

    (lx.finish(), errors)
}

/// `lex_ide` for editor recovery after an ordinary string ran past its line by mistake: every
/// ordinary string ends at the end of its line, so none can swallow the lines after it. A valid
/// multiline literal in the text is reported as unterminated.
pub fn lex_ide_line_strings(file: FileId, text: &str) -> (TokenList, Vec<Diagnostic>) {
    let mut lx = Lexer::new(file, text, expected_tokens(text));

    lx.line_strings = true;
    let errors = lx.recover();

    (lx.finish(), errors)
}

/// A comment found by `lex_with_trivia`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Comment {
    /// The whole comment, delimiters included. A line comment stops before its newline.
    pub span: Span,
    pub kind: CommentKind,
    /// False for a block comment the file ends inside (the span then runs to the end).
    pub terminated: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// Whether a comment is a `//` line comment or a `/* */` block comment.
pub enum CommentKind {
    Line,
    Block,
}

impl Comment {
    /// The comment's text without its delimiters.
    pub fn body<'t>(&self, text: &'t str) -> &'t str {
        let (s, e) = (self.span.start as usize, self.span.end as usize);

        match self.kind {
            CommentKind::Line => &text[s + 2..e],
            CommentKind::Block if self.terminated => &text[s + 2..e - 2],
            CommentKind::Block => &text[s + 2..e],
        }
    }
}

/// Editor lexing (as `lex_ide`) that also returns every comment, in source order. The token
/// stream is exactly `lex_ide`'s; comments inside strings are never reported, and an
/// unterminated block comment is returned with `terminated: false` besides its error.
pub fn lex_with_trivia(file: FileId, text: &str) -> (TokenList, Vec<Comment>, Vec<Diagnostic>) {
    LEXED_BYTES.fetch_add(text.len() as u64, Ordering::Relaxed);

    let mut lx = Lexer::new(file, text, expected_tokens(text));

    lx.comments = Some(Vec::new());
    let errors = lx.recover();
    let comments = lx.comments.take().unwrap_or_default();

    (lx.finish(), comments, errors)
}

/// A text lexed once for the features that read around a cursor (completion and its
/// snippets): the tokens without the end marker, the comments and the lexical errors, as
/// `lex_with_trivia` returns them.
pub struct Lexed {
    pub tokens: Tokens,
    pub comments: Vec<Comment>,
    pub errors: Vec<Diagnostic>,
}

/// A lexing's tokens without the end marker, in a list that a parse of the same tokens can
/// share rather than copy: a 25k-line file's are 10 MB.
#[derive(Clone)]
pub struct Tokens {
    all: Arc<TokenList>,
    len: usize,
}

impl Tokens {
    /// `all`'s tokens, leaving out an end marker at the end.
    pub fn new(all: Arc<TokenList>) -> Self {
        let len = all.len() - usize::from(all.last().is_some_and(|t| t.tok == Tok::Eof));

        Self {
            all,
            len,
        }
    }

    /// The values of the literal tokens.
    pub fn literals(&self) -> &Literals {
        self.all.literals()
    }

    /// The list the tokens are of, the end marker included.
    pub fn list(&self) -> &TokenList {
        &self.all
    }
}

impl std::ops::Deref for Tokens {
    type Target = [Token];

    fn deref(&self) -> &[Token] {
        &self.all[..self.len]
    }
}

impl Lexed {
    /// The first way this lexing differs from `other`, a lexing of the same text: the tokens
    /// (literals by value), their line breaks, the comments and the number of errors.
    pub fn difference(&self, other: &Self) -> Option<String> {
        let (a, b) = (&self.tokens, &other.tokens);

        if a.len() != b.len() {
            return Some(format!("{} tokens, not {}", a.len(), b.len()));
        }

        for (at, (x, y)) in a.iter().zip(b.iter()).enumerate() {
            if !a.literals().same_across(x.tok, b.literals(), y.tok)
                || x.span != y.span
                || x.newline_before != y.newline_before
            {
                return Some(format!("token {at}: {x:?} against {y:?}"));
            }
        }

        let (x, y) = (a.list().last(), b.list().last());

        if x.map(|t| (t.span, t.newline_before)) != y.map(|t| (t.span, t.newline_before)) {
            return Some("the end marker differs".into());
        }

        if self.comments != other.comments {
            return Some("the comments differ".into());
        }

        (self.errors.len() != other.errors.len()).then(|| "the lexical errors differ".into())
    }

    /// Lexes `text` with the editor's error recovery, dropping the end marker.
    pub fn new(file: FileId, text: &str) -> Self {
        let (tokens, comments, errors) = lex_with_trivia(file, text);

        Self {
            tokens: Tokens::new(Arc::new(tokens)),
            comments,
            errors,
        }
    }

    /// Whether `byte` lies in a string literal or a comment, as one of [`lexical_regions`] of a
    /// text without lexical errors: looked up, where those are made by lexing the text again.
    pub fn opaque_at(&self, byte: u32) -> bool {
        let token = self.tokens.partition_point(|t| t.span.start <= byte);
        let comment = self.comments.partition_point(|c| c.span.start <= byte);

        token.checked_sub(1).is_some_and(|i| {
            matches!(self.tokens[i].tok, Tok::Str(_)) && byte < self.tokens[i].span.end
        }) || comment
            .checked_sub(1)
            .is_some_and(|i| byte < self.comments[i].span.end)
    }
}

/// Verified literal/comment boundaries for incremental IDE lexical recovery.
/// No tokens or semantic facts from an older version are reused.
pub fn lexical_regions(file: FileId, text: &str) -> Result<Vec<Span>, Diagnostic> {
    let mut lx = Lexer::new(file, text, 0);

    lx.regions = Some(Vec::new());
    lx.run()?;
    Ok(lx.regions.unwrap())
}

/// A library file's lexer that the parser drives: it makes tokens as the parser comes to need
/// them, and can step over a body or value the parser defers instead of making its tokens.
///
/// The tokens, and the [`Literals`] their values are in, are the parser's own, which it passes
/// in. Each call leaves them as a complete lexing would to that point, except that a skipped
/// body is its `{` and `}` only.
pub(crate) struct LazyLexer<'a> {
    lexer: Lexer<'a>,
    done: bool,
    began: bool,
    error: Option<Diagnostic>,
}

/// How many tokens past what was asked for the lexer may make in one call.
pub(super) const FILL_BATCH: usize = 32;

impl<'a> LazyLexer<'a> {
    /// An empty token list with room for the tokens a lazy parse of `text` makes: the declarations
    /// of a library file, not the bodies (stepped over) nor the branches the platform rules out. Room
    /// for every token of the text would reserve eight times its size, for the libraries of every
    /// compile.
    pub(crate) fn buffer(text: &str) -> Vec<Token> {
        Vec::with_capacity(text.len() / 12 + 16)
    }

    pub(crate) fn new(file: FileId, text: &'a str, target: PlatformTarget) -> Self {
        Self::within(file, text, 0..text.len(), target)
    }

    /// A lazy lexer over `text[range]`, whose spans are offsets into `text`.
    pub(crate) fn within(
        file: FileId,
        text: &'a str,
        range: std::ops::Range<usize>,
        target: PlatformTarget,
    ) -> Self {
        let mut lexer = Lexer::within(file, text, range, 0);

        lexer.platform = Some(target);
        lexer.lazy = true;

        Self {
            lexer,
            done: false,
            began: false,
            error: None,
        }
    }

    /// Says whether a line break stands before the first token.
    pub(crate) fn set_newline(&mut self, newline: bool) {
        self.lexer.set_newline(newline);
    }

    /// Makes each plain statement of the file from now on one token, but for the constants whose
    /// values `rules` keeps (`Lexer::whole_statement`).
    pub(crate) fn read_whole_statements(&mut self, rules: super::ValueRules) {
        self.lexer.statements = Some(rules);
    }

    /// Whether the end of the text, or a lexical error, was reached: no token will be added.
    pub(crate) fn done(&self) -> bool {
        self.done
    }

    pub(crate) fn take_error(&mut self) -> Option<Diagnostic> {
        self.error.take()
    }

    /// Adds tokens to `toks` until it holds `want`, or the lexing is done. It goes on past
    /// `want` for a while, to spare the next call, but stops just after a `{` once it holds
    /// `want`: the tokens of a body are not made before the parser says whether it wants them.
    /// With `pause` it stops after a `{` even before then.
    pub(crate) fn fill(
        &mut self,
        toks: &mut Vec<Token>,
        lits: &mut Literals,
        want: usize,
        pause: bool,
    ) {
        if self.done || toks.len() >= want {
            return;
        }

        std::mem::swap(&mut self.lexer.out, toks);
        std::mem::swap(&mut self.lexer.lits, lits);

        if !self.began {
            self.began = true;
            self.lexer.begin();
        }

        let lexer = &mut self.lexer;
        let result = crate::intern::with_local(|local| lexer.run_to(&mut Some(local), want, pause));

        match result {
            Ok(done) => self.done = done,
            Err(error) => {
                let at = self.lexer.src.len();

                self.lexer.out.push(Token {
                    tok: Tok::Eof,
                    span: Span::new(self.lexer.file, at, at),
                    newline_before: false,
                });
                self.error = Some(error);
                self.done = true;
            }
        }

        std::mem::swap(&mut self.lexer.out, toks);
        std::mem::swap(&mut self.lexer.lits, lits);
    }

    /// With the `::` that is the last of `toks` just made (the lexer stops after one, see
    /// `Lexer::run_to`): steps over the value after it without making its tokens, up to the token
    /// that ends it. `None`, with nothing changed, when the value is not one a scan can find the
    /// end of (`skip::skip_value`) or the lexer has gone past the `::`.
    pub(crate) fn skip_value(
        &mut self,
        toks: &mut Vec<Token>,
        aggregate: bool,
        reject: &[&str],
        suffix: &[&str],
    ) -> Option<super::skip::ValueEnd> {
        std::mem::swap(&mut self.lexer.out, toks);

        let end = self
            .lexer
            .skip_value_after_colons(aggregate, reject, suffix);

        std::mem::swap(&mut self.lexer.out, toks);

        end
    }

    /// Steps over what is left of the value whose first tokens are `made`, the last this lexer
    /// made, `depth` brackets into it: where the value ends, just before its `;`, which is the
    /// next token. `None`, with nothing changed, when a scan cannot find the end.
    pub(crate) fn skip_rest_of_value(
        &mut self,
        made: &[Token],
        depth: usize,
        reject: &[&str],
        suffix: &[&str],
    ) -> Option<usize> {
        if self.done {
            return None;
        }

        self.lexer.skip_rest_of_value(made, depth, reject, suffix)
    }

    /// At the `{` that is `toks[open]`: drops the tokens after it and steps over the body to
    /// its matching `}`, which becomes `toks[open + 1]`. False, with nothing changed, when the
    /// body is one the lexer reads itself (`skip::skip_body`), holds a directive in `reject`, or the
    /// lexer cannot go back.
    pub(crate) fn skip_body(
        &mut self,
        toks: &mut Vec<Token>,
        open: usize,
        reject: &[&str],
    ) -> bool {
        std::mem::swap(&mut self.lexer.out, toks);

        let skipped = self.lexer.skip_body_at(open, reject);

        std::mem::swap(&mut self.lexer.out, toks);

        if skipped {
            self.done = false;
            self.error = None;
        }

        skipped
    }
}
