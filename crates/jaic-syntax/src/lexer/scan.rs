//! The scanner state and its token, number and string readers.
use std::sync::Arc;

use super::api::{Comment, CommentKind, FILL_BATCH, PlatformTarget};
use super::mark::Mark;
use super::punct::{INTEGER_TOO_BIG, P, match_punct};
use super::{Literals, Tok, Token, TokenList};
use crate::ast::Int128;
use crate::diagnostics::Code;
use crate::diagnostics::Diagnostic;
use crate::intern::{Local, Sym};
use crate::source::{Applicability, FileId, Span, Suggestion};

pub(super) struct Lexer<'a> {
    pub(super) file: FileId,
    pub(super) text: &'a str,
    pub(super) src: &'a [u8],
    pub(super) at: usize,
    pub(super) out: Vec<Token>,
    /// The values of the `Int`, `Float`, `Str` and `Note` tokens of `out`.
    pub(super) lits: Literals,
    pub(super) newline: bool,
    pub(super) regions: Option<Vec<Span>>,
    pub(super) comments: Option<Vec<Comment>>,
    /// The last error left a block comment or here-string open: nothing after it lexes
    /// reliably.
    pub(super) unclosed: bool,
    /// Set by `lex_for_target`.
    pub(super) platform: Option<PlatformTarget>,
    /// For each open brace, whether it belongs to a file-level `#if` the platform decided as
    /// true (so statements inside are still file level).
    pub(super) braces: Vec<bool>,
    /// How many of `braces` are not such `#if` blocks.
    pub(super) opaque_braces: usize,
    /// The index in `out` of the latest `#if` directive (`usize::MAX` before the first).
    pub(super) last_if: usize,
    /// Where the lexer is in the arms after a file-level `#if` block the platform picked, which
    /// are all dead: [`Chain`].
    pub(super) chain: super::platform_skip::Chain,
    /// What `raw_if` decided about the `{` that comes next.
    pub(super) forced: Option<bool>,
    /// Asked every `STOP_POLL_TOKENS` tokens (`lex_stoppable`).
    pub(super) stop: Option<&'a mut dyn FnMut() -> bool>,
    /// Tokens left until `stop` is asked; `u32::MAX` (never reached in practice) without one.
    countdown: u32,
    /// `stop` said yes: the lexer jumped to the end of the text and its tokens are incomplete.
    pub(super) stopped: bool,
    /// Editor lexing only: errors in a literal whose extent is clear (an unknown escape, a number
    /// too big or without digits). The literal still becomes a token, so the statement around it
    /// parses and its declaration keeps its name; strict lexing fails on them instead.
    soft: Option<Vec<Diagnostic>>,
    /// Editor recovery only (`lex_ide_line_strings`): an ordinary string ends at the end of its
    /// line, unterminated, even after a `\` that would continue it.
    pub(super) line_strings: bool,
    /// Lazy lexing only: the lexer's state just after each `{` it made, so that the parser can
    /// go back to one and step over the body.
    pub(super) marks: Vec<Mark>,
    /// Whether `marks` are kept.
    pub(super) lazy: bool,
    /// Set for a file whose plain statements are made into one token each (`statement.rs`).
    pub(super) statements: Option<super::ValueRules>,
    /// The end of a `::` whose value `whole_statement` found no end of.
    pub(super) no_skip_at: usize,
}

/// How many tokens `lex_stoppable` makes between two questions to `stop`. Long scans inside one
/// token (comments, strings) pay into the same countdown, one unit per `SCAN_UNIT` bytes, so a
/// huge comment is asked about as often as the same weight of tokens.
pub const STOP_POLL_TOKENS: u32 = 1024;

/// How many bytes of a long scan count as one token for the countdown.
const SCAN_UNIT: usize = 64;

/// A long scan pays into the countdown once per this many bytes, not per byte.
pub(super) const SCAN_CHUNK: usize = 4096;

/// The offset just past the closing quote of a string whose body starts at `at`.
pub(super) fn skip_string(src: &[u8], mut at: usize) -> usize {
    while at < src.len() && src[at] != b'"' {
        if src[at] == b'\\' {
            at += 1;
        }

        at += 1;
    }

    at
}

/// Where the text of a note ends, given the position just after its `@`. The text stops at
/// whitespace and at a `)`, `]` or `}` that closes nothing the note opened (`,` and `;` are part of the text). A `(`,
/// `[` or `{` starts a group that runs, spaces and strings included, to its closer.
/// `Err` carries the end of the line when a group is still open there.
pub(super) fn note_end(src: &[u8], from: usize) -> Result<usize, usize> {
    let mut closers: Vec<u8> = Vec::new();
    let mut at = from;

    while at < src.len() {
        let b = src[at];

        if closers.is_empty() {
            if b.is_ascii_whitespace() || matches!(b, b')' | b']' | b'}') {
                break;
            }
        } else if b == b'\n' {
            return Err(at);
        }

        match b {
            b'(' => closers.push(b')'),
            b'[' => closers.push(b']'),
            b'{' => closers.push(b'}'),
            // A closer ends the innermost group of its kind, and any group opened inside it
            // (`@a(.{x=1,)`); one that matches nothing open is plain text.
            b')' | b']' | b'}' => {
                if let Some(i) = closers.iter().rposition(|&c| c == b) {
                    closers.truncate(i);
                }
            }
            b'"' if !closers.is_empty() => at = skip_string(src, at + 1).min(src.len() - 1),
            _ => {}
        }

        at += 1;
    }

    if closers.is_empty() {
        Ok(at)
    } else {
        Err(at)
    }
}

/// Which bytes can continue an identifier: letters, digits, `_` and every non-ASCII byte. A table
/// lookup, since identifiers are most of what the lexer reads.
static IDENT_CHAR: [bool; 256] = {
    let mut table = [false; 256];
    let mut c = 0;

    while c < 256 {
        let b = c as u8;

        table[c] = b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80;
        c += 1;
    }

    table
};

/// `IDENT_CHAR` without `0xC2`, the first byte of a no-break space, so that the one-lookup run
/// over a name stops there too.
static IDENT_RUN: [bool; 256] = {
    let mut table = IDENT_CHAR;

    table[0xc2] = false;
    table
};

/// Whether the bytes of `src` at `at` are U+00A0, the no-break space, which is a blank.
pub(super) fn is_no_break_space(src: &[u8], at: usize) -> bool {
    src.get(at) == Some(&0xc2) && src.get(at + 1) == Some(&0xa0)
}

/// Where the name that reaches `at` ends: at the first byte that cannot continue one, or at a
/// no-break space.
#[inline(always)]
pub(super) fn word_end(src: &[u8], mut at: usize) -> usize {
    while let Some(&c) = src.get(at) {
        if IDENT_RUN[c as usize] {
            at += 1;
        } else if c == 0xc2 && !is_no_break_space(src, at) {
            // `µ` and the rest of U+0080 to U+00BF start with that byte too.
            at += 2;
        } else {
            break;
        }
    }

    at
}

/// Whether a name can start at `at`.
pub(super) fn starts_name(src: &[u8], at: usize) -> bool {
    src.get(at).copied().is_some_and(is_ident_start) && !is_no_break_space(src, at)
}

/// `Sym::intern`, through the thread's cache when the lexer holds it.
#[inline(always)]
pub(super) fn intern(local: &mut Option<&mut Local<'_>>, text: &str) -> Sym {
    match local {
        Some(local) => local.intern(text),
        None => Sym::intern(text),
    }
}

#[inline]
pub(super) fn is_ident_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_' || c >= 0x80
}

pub(crate) fn is_ident_char(c: u8) -> bool {
    IDENT_CHAR[c as usize]
}

impl<'a> Lexer<'a> {
    /// A lexer over `text` with room for `tokens` tokens.
    pub(super) fn new(file: FileId, text: &'a str, tokens: usize) -> Self {
        Self::within(file, text, 0..text.len(), tokens)
    }

    /// A lexer over `text[range]`, whose spans are offsets into `text`, with room for
    /// `tokens` tokens.
    pub(super) fn within(
        file: FileId,
        text: &'a str,
        range: std::ops::Range<usize>,
        tokens: usize,
    ) -> Self {
        crate::work::visit(range.len());
        let text = &text[..range.end];

        Lexer {
            file,
            text,
            src: text.as_bytes(),
            at: range.start,
            out: Vec::with_capacity(tokens),
            lits: Literals::default(),
            newline: true,
            regions: None,
            comments: None,
            unclosed: false,
            platform: None,
            braces: Vec::new(),
            opaque_braces: 0,
            last_if: usize::MAX,
            chain: super::platform_skip::Chain::None,
            forced: None,
            stop: None,
            countdown: u32::MAX,
            stopped: false,
            soft: None,
            line_strings: false,
            marks: Vec::new(),
            lazy: false,
            statements: None,
            no_skip_at: usize::MAX,
        }
    }

    /// Whether a line break separates the first token from the one before it (see `relex`).
    pub(super) fn set_newline(&mut self, newline: bool) {
        self.newline = newline;
    }

    /// The tokens made so far with their values.
    pub(super) fn finish(&mut self) -> TokenList {
        TokenList::from_parts(
            std::mem::take(&mut self.out),
            std::mem::take(&mut self.lits),
        )
    }

    /// Ask `stop` every `STOP_POLL_TOKENS` tokens from now on.
    pub(super) fn set_stop(&mut self, stop: &'a mut dyn FnMut() -> bool) {
        self.stop = Some(stop);
        self.countdown = STOP_POLL_TOKENS;
    }

    /// The countdown ran out: ask `stop` and, when it says yes, move to the end of the text so
    /// the main loop finishes with the end marker.
    #[cold]
    fn poll_stop(&mut self) {
        self.countdown = STOP_POLL_TOKENS;

        if let Some(stop) = self.stop.as_mut()
            && stop()
        {
            self.stopped = true;
            self.at = self.src.len();
        }
    }

    /// A scan that began at `*mark` has reached `self.at`: pay for the bytes in between and
    /// ask `stop` when the countdown runs out. True means stop: the lexer is at the end of the
    /// text and the scan must return. Called once per `SCAN_CHUNK` bytes, never per byte.
    #[cold]
    fn pay_scan(&mut self, mark: &mut usize) -> bool {
        let bytes = self.at - *mark;

        *mark = self.at;

        if self.stop.is_none() {
            return false;
        }

        self.countdown = self.countdown.saturating_sub((bytes / SCAN_UNIT) as u32);

        if self.countdown == 0 {
            self.poll_stop();
        }

        self.stopped
    }

    /// The next `SCAN_CHUNK` bytes: the most a long scan looks at between two payments.
    fn window(&self) -> &'a [u8] {
        let src = self.src;
        &src[self.at..(self.at + SCAN_CHUNK).min(src.len())]
    }

    /// Whether a scan that began at `mark` is due to `pay_scan`.
    #[inline(always)]
    fn scan_due(&self, mark: usize) -> bool {
        self.at - mark >= SCAN_CHUNK
    }

    /// Run to the end, restarting after each error; the errors in order.
    pub(super) fn recover(&mut self) -> Vec<Diagnostic> {
        let text = self.text;
        let mut errors = Vec::new();

        self.soft = Some(Vec::new());

        while let Err(mut error) = self.run() {
            let start = error.span.start as usize;
            let end = text[start..].find('\n').map_or(text.len(), |i| start + i);

            error.span.end = end as u32;
            // An unclosed comment/here-string has no trustworthy internal token boundaries.
            let opaque = std::mem::take(&mut self.unclosed);

            errors.push(error);
            self.at = if opaque {
                text.len()
            } else {
                end
            };
            self.newline = true;
        }

        errors.extend(self.soft.take().unwrap_or_default());
        errors.sort_by_key(|e| e.span.start);
        errors
    }

    /// Keeps `error` for `recover` when editor lexing allows the literal to go on, else returns it
    /// to fail the lex.
    fn soft_err(&mut self, error: Diagnostic) -> Result<(), Diagnostic> {
        match self.soft.as_mut() {
            Some(soft) => {
                soft.push(error);
                Ok(())
            }
            None => Err(error),
        }
    }

    fn unclosed_err(&mut self, code: Code, start: usize, msg: &str) -> Diagnostic {
        self.unclosed = true;
        self.err(code, start, msg)
    }

    fn err(&self, code: Code, start: usize, msg: &str) -> Diagnostic {
        let mut end = self.at.max(start + 1).min(self.src.len().max(start + 1));

        // A span covers whole characters: the renderer slices the text with it.
        while end < self.text.len() && !self.text.is_char_boundary(end) {
            end += 1;
        }

        Diagnostic::new(code, Span::new(self.file, start, end), msg)
    }

    fn peek(&self, n: usize) -> u8 {
        *self.src.get(self.at + n).unwrap_or(&0)
    }

    #[inline(always)]
    pub(super) fn push(&mut self, tok: Tok, start: usize) {
        if matches!(tok, Tok::Str(_))
            && let Some(regions) = self.regions.as_mut()
        {
            regions.push(Span::new(self.file, start, self.at));
        }

        if self.chain != super::platform_skip::Chain::None {
            self.advance_chain(tok);
        }

        self.out.push(Token {
            tok,
            span: Span::new(self.file, start, self.at),
            newline_before: self.newline,
        });
        self.newline = false;
        self.countdown -= 1;

        if self.countdown == 0 {
            self.poll_stop();
        }
    }

    pub(super) fn run(&mut self) -> Result<(), Diagnostic> {
        // A stoppable lexing calls out to its `stop` as it runs, which may intern.
        if self.stop.is_some() {
            return self.run_with(&mut None);
        }

        crate::intern::with_local(|local| self.run_with(&mut Some(local)))
    }

    fn run_with(&mut self, local: &mut Option<&mut Local<'_>>) -> Result<(), Diagnostic> {
        self.begin();
        self.run_to(local, usize::MAX, false)?;

        Ok(())
    }

    /// Lexes tokens until the end marker (true), or until `want` tokens exist and the last is a
    /// `{` (false), or `FILL_BATCH` more than that. Stops after a `{` before `want` with `pause`.
    /// One loop serves a whole lexing and a lazy one, so what a token takes is made in one place.
    pub(super) fn run_to(
        &mut self,
        local: &mut Option<&mut Local<'_>>,
        want: usize,
        pause: bool,
    ) -> Result<bool, Diagnostic> {
        loop {
            if self.step(local)? {
                return Ok(true);
            }

            // After a `{` the parser may step over the body, and after a `::` over the value
            // (`LazyLexer::skip_value`); the tokens of neither are made before it says.
            if (pause || self.out.len() >= want)
                && self.out.last().is_some_and(|t| {
                    t.tok == Tok::Punct(P::LBrace)
                        || (self.lazy && t.tok == Tok::Punct(P::ColonColon))
                })
            {
                return Ok(false);
            }

            if self.out.len() >= want.saturating_add(FILL_BATCH) {
                return Ok(false);
            }
        }
    }

    /// Skips a byte order mark and a `#!` line at the start of the text.
    pub(super) fn begin(&mut self) {
        // A range lexed again may begin further on, where `#!` is no shebang.
        if self.at != 0 {
            return;
        }

        // Skip a UTF-8 byte order mark.
        if self.src.starts_with(&[0xEF, 0xBB, 0xBF]) {
            self.at = 3;
        }

        // A `#!` line at the very start (`#!/usr/bin/env jai`) is ignored, so a script can be run
        // directly.
        if self.src[self.at..].starts_with(b"#!") {
            while self.at < self.src.len() && self.src[self.at] != b'\n' {
                self.at += 1;
            }
        }
    }

    /// Lexes one token, or the end marker (true). Trivia before it is stepped over.
    #[inline(always)]
    fn step(&mut self, local: &mut Option<&mut Local<'_>>) -> Result<bool, Diagnostic> {
        self.skip_trivia()?;

        if self.at >= self.src.len() {
            let at = self.at;

            self.push(Tok::Eof, at);

            return Ok(true);
        }

        if let Some(rules) = self.statements
            && self.whole_statement(rules, local)
        {
            return Ok(false);
        }

        let start = self.at;
        let c = self.src[self.at];

        if is_ident_start(c) {
            let sym = self.ident_with_separators(local);

            self.push(Tok::Ident(sym), start);
        } else if c.is_ascii_digit() || c == b'.' && self.at_leading_dot_float() {
            let tok = self.number(start)?;

            self.push(tok, start);
        } else if c == b'"' {
            self.at += 1;
            let s = self.string_body(start)?;

            let lit = self.lits.add_str(s);

            self.push(Tok::Str(lit), start);
        } else if c == b'#' && {
            let mut skip = 1;

            while matches!(self.peek(skip), b' ' | b'\t') {
                skip += 1;
            }

            is_ident_start(self.peek(skip))
        } {
            // `# import` (with spaces) is accepted as `#import`.
            self.at += 1;

            while matches!(self.peek(0), b' ' | b'\t') {
                self.at += 1;
            }

            let name = self.ident();

            if name == "string" {
                let s = self.here_string(start)?;

                let lit = self.lits.add_str(s);

                self.push(Tok::Str(lit), start);
            } else {
                let sym = intern(local, name);

                if name == "if" {
                    self.last_if = self.out.len();
                }

                self.push(Tok::Directive(sym), start);

                if name == "if" {
                    self.raw_if(local);
                }
            }
        } else if c == b'@' {
            self.at += 1;
            // A note's text ends at whitespace, `,`, `;` or an unmatched closing bracket;
            // brackets it opens itself hold whatever they enclose (`@range(1, 64)`).
            let from = self.at;

            // The corpus's working programs write help text as `@"?If set ..."` (Argparse
            // style), so a note that starts with a quote is read as a string.
            if self.peek(0) == b'"' {
                self.at += 1;
                let s = self.string_body(start)?;
                let note: Arc<str> = String::from_utf8_lossy(&s).into();

                let lit = self.lits.add_note(note);

                self.push(Tok::Note(lit), start);

                return Ok(false);
            }

            match note_end(self.src, self.at) {
                Ok(end) => self.at = end,
                Err(end) => {
                    self.at = end;

                    return Err(self
                        .err(
                            Code::LexUnterminatedNote,
                            start,
                            "a note's bracket is not closed on its line",
                        )
                        .with_help("close the bracket, or write the note without one"));
                }
            }

            let text = &self.src[from..self.at];

            if text.is_empty() {
                return Err(self
                    .err(
                        Code::LexUnexpectedCharacter,
                        start,
                        "`@` starts a note, and this one has no name",
                    )
                    .with_help(
                        "write the note's name right after it, such as `@Note`, or remove the `@`",
                    ));
            }

            // `@help"two words"`: the note stops at the space, and the leftover quote
            // would start a string.
            #[expect(
                clippy::naive_bytecount,
                reason = "the text is one short word; a bytecount dependency is not worth it"
            )]
            let odd_quotes = text.iter().filter(|&&b| b == b'"').count() % 2 == 1;

            if odd_quotes {
                return Err(self
                    .err(
                        Code::LexUnterminatedNote,
                        start,
                        "a quote in a note is not closed before the next whitespace",
                    )
                    .with_help("put the text in parentheses, such as `@help(\"two words\")`"));
            }

            let note: Arc<str> = String::from_utf8_lossy(text).into();

            let lit = self.lits.add_note(note);

            self.push(Tok::Note(lit), start);
        } else {
            let Some((len, p)) = match_punct(&self.src[self.at..]) else {
                self.at += 1;
                return Err(self
                    .err(
                        Code::LexUnexpectedCharacter,
                        start,
                        &format!("unexpected character `{}`", c as char),
                    )
                    .with_help("remove it, or write it inside a string literal"));
            };

            self.at += len;
            self.push(Tok::Punct(p), start);

            if self.platform.is_some() {
                self.track_brace(p);

                if self.lazy && p == P::LBrace {
                    self.mark_brace();
                }
            }
        }

        Ok(false)
    }

    /// At a `.`: `.5` is a float literal unless the dot continues an expression (`x.5`, `1..5`).
    fn at_leading_dot_float(&self) -> bool {
        if !self.peek(1).is_ascii_digit() {
            return false;
        }

        let after_operand = self.at > 0 && !self.src[..self.at].ends_with(&[0xc2, 0xa0]) && {
            let prev = self.src[self.at - 1];

            is_ident_char(prev)
                || matches!(prev, b']' | b'.' | b'"')
                || (prev == b')' && !self.closes_cast(self.at - 1))
        };
        !after_operand
    }

    /// True if the `)` at `close` ends a `cast(...)` or `cast,flag(...)` prefix, which takes an
    /// operand after it.
    fn closes_cast(&self, close: usize) -> bool {
        let mut depth = 0usize;
        let mut at = close;

        loop {
            match self.src[at] {
                b')' => depth += 1,
                b'(' => {
                    depth -= 1;

                    if depth == 0 {
                        break;
                    }
                }
                _ => {}
            }

            if at == 0 {
                return false;
            }

            at -= 1;
        }

        // Back over the flags, each a name after a comma, to the first name.
        let mut end = self.before_blanks(at);

        loop {
            let mut start = end;

            while start > 0
                && is_ident_char(self.src[start - 1])
                && !self.src[..start].ends_with(&[0xc2, 0xa0])
            {
                start -= 1;
            }

            if start == end || &self.src[start..end] == b"cast" {
                return start < end;
            }

            let comma = self.before_blanks(start);

            if comma == 0 || self.src[comma - 1] != b',' {
                return false;
            }

            end = self.before_blanks(comma - 1);
        }
    }

    /// Where the blanks that end at `end` start.
    fn before_blanks(&self, mut end: usize) -> usize {
        loop {
            if end > 0 && matches!(self.src[end - 1], b' ' | b'\t') {
                end -= 1;
            } else if self.src[..end].ends_with(&[0xc2, 0xa0]) {
                end -= 2;
            } else {
                return end;
            }
        }
    }

    fn ident(&mut self) -> &'a str {
        let s = self.at;

        self.at = word_end(self.src, s);
        // Identifiers end at an ASCII byte, a no-break space or the end: a char boundary.
        self.text.get(s..self.at).unwrap_or("?")
    }

    /// Identifiers may contain `\\` as an ignored visual separator: `group\\_fraction`. A trailing
    /// backslash pads a short name to line up with its neighbours (`arrow.to\\, x` next to
    /// `arrow.from, x`) and is dropped too.
    fn ident_with_separators(&mut self, local: &mut Option<&mut Local<'_>>) -> Sym {
        let first = self.ident();

        if self.peek(0) != b'\\' {
            return intern(local, first);
        }

        let mut name = String::from(first);

        while self.peek(0) == b'\\' {
            let mut skip = 1;

            while matches!(self.peek(skip), b' ' | b'\t') {
                skip += 1;
            }

            self.at += skip;

            if word_end(self.src, self.at) == self.at {
                break;
            }

            name.push_str(self.ident());
        }

        intern(local, &name)
    }

    fn note_comment(&mut self, start: usize, kind: CommentKind, terminated: bool) {
        let span = Span::new(self.file, start, self.at);

        if let Some(comments) = self.comments.as_mut() {
            comments.push(Comment {
                span,
                kind,
                terminated,
            });
        }
    }

    /// Steps over blanks, newlines and comments. Almost every call finds only blanks, so that
    /// case is inline and a comment or a no-break space goes to `skip_trivia_slow`.
    #[inline(always)]
    fn skip_trivia(&mut self) -> Result<(), Diagnostic> {
        let rest = &self.src[self.at..];
        let mut run = 0;

        while let Some(&c) = rest.get(run) {
            match c {
                b'\n' => self.newline = true,
                b' ' | b'\t' | b'\r' | 0x0c | 0x0b => {}
                _ => break,
            }

            run += 1;
        }

        self.at += run;

        if run >= SCAN_CHUNK && self.pay_scan(&mut (self.at - run)) {
            return Ok(());
        }

        match rest.get(run) {
            Some(b'/' | 0xc2) => self.skip_trivia_slow(),
            _ => Ok(()),
        }
    }

    fn skip_trivia_slow(&mut self) -> Result<(), Diagnostic> {
        loop {
            // Blanks and newlines are nearly all of the trivia: step over a run in one loop.
            let rest = &self.src[self.at..];
            let mut run = 0;

            while let Some(&c) = rest.get(run) {
                match c {
                    b'\n' => self.newline = true,
                    b' ' | b'\t' | b'\r' | 0x0c | 0x0b => {}
                    _ => break,
                }

                run += 1;
            }

            self.at += run;

            if run >= SCAN_CHUNK && self.pay_scan(&mut (self.at - run)) {
                return Ok(());
            }

            let c = self.peek(0);

            if c == 0xc2 && self.peek(1) == 0xa0 {
                // U+00A0 (no-break space) separates tokens like a space.
                self.at += 2;
            } else if c == b'/' && self.peek(1) == b'/' {
                let start = self.at;

                self.at = super::skip::line_end(self.src, start);

                if let Some(regions) = self.regions.as_mut() {
                    regions.push(Span::new(self.file, start, self.at));
                }

                self.note_comment(start, CommentKind::Line, true);
            } else if c == b'/' && self.peek(1) == b'*' {
                let start = self.at;

                self.at += 2;
                let mut depth = 1;
                let mut mark = start;

                while depth > 0 {
                    if self.scan_due(mark) && self.pay_scan(&mut mark) {
                        return Ok(());
                    }

                    // Step over the bytes that can neither open, close nor count a line, a
                    // chunk at a time so the scan can be asked about.
                    let rest = self.window();
                    let special = rest.iter().position(|&c| matches!(c, b'/' | b'*' | b'\n'));

                    self.at += special.unwrap_or(rest.len());

                    if special.is_none() && self.at < self.src.len() {
                        continue;
                    }

                    if self.at >= self.src.len() {
                        self.note_comment(start, CommentKind::Block, false);
                        let end = Span::new(self.file, self.src.len(), self.src.len());

                        return Err(self
                            .unclosed_err(
                                Code::LexUnterminatedBlockComment,
                                start,
                                "unterminated block comment",
                            )
                            .with_suggestion(
                                Suggestion::insert(
                                    "close the comment at the end of the file with `*/`",
                                    end,
                                    "*/\n",
                                    Applicability::MaybeIncorrect,
                                )
                                .with_action("Insert `*/`"),
                            ));
                    }

                    if self.peek(0) == b'/' && self.peek(1) == b'*' {
                        depth += 1;
                        self.at += 2;
                    } else if self.peek(0) == b'*' && self.peek(1) == b'/' {
                        depth -= 1;
                        self.at += 2;
                    } else {
                        if self.peek(0) == b'\n' {
                            self.newline = true;
                        }

                        self.at += 1;
                    }
                }

                if let Some(regions) = self.regions.as_mut() {
                    regions.push(Span::new(self.file, start, self.at));
                }

                self.note_comment(start, CommentKind::Block, true);
            } else {
                return Ok(());
            }
        }
    }

    fn number(&mut self, start: usize) -> Result<Tok, Diagnostic> {
        let radix_prefix = |c: u8| match c {
            b'x' | b'X' => Some(16),
            b'b' | b'B' => Some(2),
            b'h' | b'H' => Some(0), // hex float bit pattern
            _ => None,
        };

        if self.peek(0) == b'0'
            && let Some(radix) = radix_prefix(self.peek(1))
        {
            self.at += 2;
            let digits_start = self.at;
            let base = if radix == 0 {
                16
            } else {
                radix
            };
            let mut value: u128 = 0;
            let mut too_big = false;

            while self.at < self.src.len() {
                let ch = self.src[self.at];

                if ch == b'_' {
                    self.at += 1;
                    continue;
                }

                let Some(d) = (ch as char).to_digit(base) else {
                    break;
                };

                match value
                    .checked_mul(base as u128)
                    .and_then(|v| v.checked_add(d as u128))
                {
                    Some(v) => value = v,
                    None => too_big = true,
                }

                self.at += 1;
            }

            if too_big {
                let error = self.err(Code::LexIntegerTooBig, start, INTEGER_TOO_BIG);

                self.soft_err(error)?;
                value = u128::MAX;
            }

            if self.at == digits_start {
                let prefix = &self.text[start..self.at];
                let example = match radix {
                    16 => "0xFF",
                    2 => "0b1010",
                    _ => "0h3F800000",
                };
                let error = self
                    .err(
                        Code::LexExpectedDigits,
                        start,
                        &format!("expected digits after `{prefix}`"),
                    )
                    .with_help(format!(
                        "write the number's digits after the prefix, such as `{example}`"
                    ));

                self.soft_err(error)?;

                return Ok(Tok::Int(self.lits.add_int(Int128::new(0))));
            }

            if radix == 0 {
                let ndigits = self.src[digits_start..self.at]
                    .iter()
                    .filter(|&&c| c != b'_')
                    .count();

                if !matches!(ndigits, 4 | 8 | 16 | 32) {
                    return Err(self
                        .err(
                            Code::LexHexFloatBit,
                            start,
                            "a hex float bit pattern requires 4, 8, 16 or 32 hex digits",
                        )
                        .with_help(
                            "write the bits of the float after `0h`, such as `0h3F800000` for a \
                             32-bit `1.0`",
                        ));
                }

                // The checker reads the exact bits of a 4 or 32 digit pattern again from the
                // source text; the value held here is only the nearest `f64`.
                let float = match ndigits {
                    4 => super::floats::half_to_f64(value as u16),
                    8 => f64::from(f32::from_bits(value as u32)),
                    16 => f64::from_bits(value as u64),
                    _ => super::floats::quad_to_f64(value),
                };

                return Ok(Tok::Float(self.lits.add_float(float)));
            }

            return Ok(Tok::Int(self.lits.add_int(Int128::new(value))));
        }

        let begin = self.at;
        let mut is_float = false;
        let mut separated = false;

        while self.at < self.src.len() {
            let ch = self.src[self.at];

            if ch.is_ascii_digit() {
            } else if ch == b'_' {
                separated = true;
            } else if ch == b'.' && !is_float && self.peek(1).is_ascii_digit() {
                is_float = true;
            } else if ch == b'.'
                && !is_float
                && self.peek(1) != b'.'
                && !starts_name(self.src, self.at + 1)
            {
                // `1.` is a float literal; `1..2` is a range; `1.foo` is a member access.
                is_float = true;
            } else if (ch == b'e' || ch == b'E')
                && (self.peek(1).is_ascii_digit()
                    || ((self.peek(1) == b'-' || self.peek(1) == b'+')
                        && self.peek(2).is_ascii_digit()))
            {
                is_float = true;
                self.at += 1;
            } else {
                break;
            }

            self.at += 1;
        }

        // The literal as Rust reads it: only one with digit separators is copied, to drop them.
        let source: &'a str = self.text;
        let written = &source[begin..self.at];

        // Up to 19 plain digits always fit a `u64`, which is much cheaper to read than a `u128`.
        if !is_float && !separated && written.len() <= 19 {
            let value = written
                .bytes()
                .fold(0u64, |value, digit| value * 10 + u64::from(digit - b'0'));

            return Ok(Tok::Int(self.lits.add_int(Int128::new(u128::from(value)))));
        }

        let text: std::borrow::Cow<'_, str> = if separated {
            written.replace('_', "").into()
        } else {
            written.into()
        };

        if is_float {
            // Digits with at most one point and one exponent always read as a float; one too
            // large for `f64` becomes infinity.
            let float = text.parse::<f64>().unwrap_or(f64::INFINITY);

            Ok(Tok::Float(self.lits.add_float(float)))
        } else {
            if let Ok(v) = text.parse::<u128>() {
                return Ok(Tok::Int(self.lits.add_int(Int128::new(v))));
            }

            let error = self.err(Code::LexIntegerTooBig, start, INTEGER_TOO_BIG);

            self.soft_err(error)?;
            Ok(Tok::Int(self.lits.add_int(Int128::new(u128::MAX))))
        }
    }

    fn string_body(&mut self, start: usize) -> Result<Vec<u8>, Diagnostic> {
        let mut out = Vec::new();
        let mut mark = self.at;

        loop {
            if self.scan_due(mark) && self.pay_scan(&mut mark) {
                return Ok(out);
            }

            // Copy the plain run in one go.
            let rest = self.window();
            let run = if self.line_strings {
                rest.iter().position(|&c| matches!(c, b'"' | b'\\' | b'\n'))
            } else {
                rest.iter().position(|&c| c == b'"' || c == b'\\')
            };
            let Some(run) = run else {
                self.push_quoted_run(&mut out, rest.len());

                if self.at >= self.src.len() {
                    return Err(self.err(
                        Code::LexUnterminatedStringLiteral,
                        start,
                        "unterminated string literal",
                    ));
                }

                continue;
            };

            self.push_quoted_run(&mut out, run);
            let Some(&c) = self.src.get(self.at) else {
                return Err(self.err(
                    Code::LexUnterminatedStringLiteral,
                    start,
                    "unterminated string literal",
                ));
            };

            if c == b'\n' || (self.line_strings && c == b'\\' && self.peek(1) == b'\n') {
                // Only `line_strings` stops at a newline: the string ends before it.
                return Err(self.err(
                    Code::LexUnterminatedStringLiteral,
                    start,
                    "unterminated string literal",
                ));
            }

            self.at += 1;

            match c {
                b'"' => return Ok(out),
                b'\\' => {
                    let Some(&e) = self.src.get(self.at) else {
                        return Err(self.err(
                            Code::LexUnterminatedStringLiteral,
                            start,
                            "unterminated string literal",
                        ));
                    };

                    self.at += 1;
                    let escape_start = self.at - 2;

                    match e {
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'0' => out.push(0),
                        b'e' => out.push(0x1b),
                        b'a' => out.push(0x07),
                        b'b' => out.push(0x08),
                        b'f' => out.push(0x0c),
                        b'v' => out.push(0x0b),
                        b'%' => out.push(0x1f),
                        b'\\' | b'"' | b'\'' => out.push(e),
                        b'\n' => {}
                        b'\r' if self.peek(0) == b'\n' => self.at += 1,
                        b'x' => {
                            let v = self.hex_digits(2, escape_start, e)?;

                            out.push(v as u8);
                        }
                        b'd' => {
                            let mut v = 0u32;

                            for _ in 0..3 {
                                let d = self.peek(0);

                                if !d.is_ascii_digit() {
                                    return Err(self
                                        .err(
                                            Code::LexExpectedThreeDecimal,
                                            escape_start,
                                            "expected three decimal digits after `\\d`",
                                        )
                                        .with_help(
                                            "write exactly three digits, such as `\\d065`",
                                        ));
                                }

                                v = v * 10 + (d - b'0') as u32;
                                self.at += 1;
                            }

                            if v > u32::from(u8::MAX) {
                                let escape = &self.text[escape_start..self.at];
                                let error = self
                                    .err(
                                        Code::LexExpectedThreeDecimal,
                                        escape_start,
                                        &format!("`{escape}` is larger than 255, the largest byte"),
                                    )
                                    .with_help("`\\d` writes one byte, from `\\d000` to `\\d255`");

                                self.soft_err(error)?;
                            }

                            out.push(v as u8);
                        }
                        b'u' | b'U' => {
                            let n = if e == b'u' {
                                4
                            } else {
                                8
                            };
                            let v = self.hex_digits(n, escape_start, e)?;
                            let ch = char::from_u32(v).ok_or_else(|| {
                                self.err(
                                    Code::LexInvalidUnicodeEscape,
                                    escape_start,
                                    "invalid unicode escape",
                                )
                                .with_help(
                                    "a unicode escape names one character: its value cannot be a \
                                     surrogate (D800 to DFFF) or above 10FFFF",
                                )
                            })?;
                            let mut buf = [0; 4];

                            out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                        }
                        _ => {
                            // The escaped character may be several bytes long.
                            let ch = self.text[self.at - 1..].chars().next().unwrap_or('?');

                            self.at += ch.len_utf8() - 1;
                            let backslash = self.at - 1 - ch.len_utf8();
                            let escape = Span::new(self.file, backslash, self.at);

                            let error = self
                                .err(
                                    Code::LexUnknownEscapeSequence,
                                    backslash,
                                    &format!("unknown escape sequence '\\{ch}'"),
                                )
                                .with_suggestion(
                                    Suggestion::replace(
                                        "write a literal backslash by doubling it",
                                        escape,
                                        format!("\\\\{ch}"),
                                        Applicability::MaybeIncorrect,
                                    )
                                    .with_action("Escape the backslash"),
                                );
                            let mut buf = [0; 4];

                            self.soft_err(error)?;
                            out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                        }
                    }
                }
                b'\n' => {
                    self.newline = true;
                    out.push(b'\n');
                }
                _ => out.push(c),
            }
        }
    }

    /// Appends the next `len` bytes of a quoted string and passes them. A line ending in the
    /// string is `\n`, so the `\r` of a CRLF is left out.
    fn push_quoted_run(&mut self, out: &mut Vec<u8>, len: usize) {
        let src = self.src;
        let end = self.at + len;
        let mut from = self.at;

        for at in self.at..end {
            if src[at] == b'\r' && src.get(at + 1) == Some(&b'\n') {
                out.extend_from_slice(&src[from..at]);
                from = at + 1;
            }
        }

        out.extend_from_slice(&src[from..end]);
        self.at = end;
    }

    /// The `n` hex digits after an escape `\x`, `\u` or `\U` (`escape`) that starts at `start`.
    fn hex_digits(&mut self, n: usize, start: usize, escape: u8) -> Result<u32, Diagnostic> {
        let mut v = 0u32;

        for _ in 0..n {
            let d = (self.peek(0) as char).to_digit(16).ok_or_else(|| {
                let letter = escape as char;
                let example = match escape {
                    b'x' => "\\x0A",
                    b'u' => "\\u00E9",
                    _ => "\\U0001F600",
                };

                self.err(
                    Code::LexExpectedHexDigits,
                    start,
                    &format!("expected {n} hex digits after `\\{letter}`"),
                )
                .with_help(format!("write all {n} digits, such as `{example}`"))
            })?;

            v = v * 16 + d;
            self.at += 1;
        }

        Ok(v)
    }

    /// `#string TERMINATOR` (optionally `#string,cr TERM` or `#string,\% TERM`).
    fn here_string(&mut self, start: usize) -> Result<Vec<u8>, Diagnostic> {
        let header = super::here::header(self.src, self.at);

        self.at = header.end;

        if header.tag.is_empty() {
            return Err(self
                .unclosed_err(
                    Code::LexExpectedStringTerminator,
                    start,
                    "expected here-string terminator",
                )
                .with_help(
                    "name the terminator after `#string`, such as `#string END`, and end the text \
                     with `END` on a line of its own",
                ));
        }

        let (escape_percent, cr) = (header.escape_percent, header.cr);
        let src = self.src;
        let tag = &src[header.tag.clone()];

        // Body starts on the next line; only whitespace may follow the name.
        while matches!(self.src.get(self.at), Some(b' ' | b'\t' | b'\r')) {
            self.at += 1;
        }

        if self.at < self.src.len() && self.src[self.at] != b'\n' {
            let junk = self.at;

            self.at += 1;

            return Err(self.err(
                Code::LexTextAfterStringTerminator,
                junk,
                "a here-string's terminator name must end its line",
            ));
        }

        self.at += 1;
        let body_start = self.at.min(self.src.len());
        let mut mark = body_start;

        while self.at < self.src.len() {
            if self.scan_due(mark) && self.pay_scan(&mut mark) {
                return Ok(Vec::new());
            }

            let line_end = self.src[self.at..]
                .iter()
                .position(|&c| c == b'\n')
                .map_or(self.src.len(), |p| self.at + p);
            let line = &self.src[self.at..line_end];
            let indent = line
                .iter()
                .take_while(|&&c| c == b' ' || c == b'\t')
                .count();
            let trimmed = &line[indent..];

            if trimmed.starts_with(tag) && word_end(trimmed, tag.len()) == tag.len() {
                // Every line ending, including the one before the terminator line, is part of
                // the string, normalized to `\n` (`\r\n` with `#string,cr`).
                let mut body = Vec::with_capacity(self.at - body_start);

                for &c in &self.src[body_start..self.at] {
                    match c {
                        b'\r' => {}
                        b'\n' if cr => body.extend_from_slice(b"\r\n"),
                        c => body.push(c),
                    }
                }

                if escape_percent {
                    let mut out = Vec::with_capacity(body.len());
                    let mut i = 0;

                    while i < body.len() {
                        if body[i] == b'\\' && body.get(i + 1) == Some(&b'%') {
                            out.push(0x1f);
                            i += 2;
                        } else {
                            out.push(body[i]);
                            i += 1;
                        }
                    }

                    body = out;
                }

                self.at += indent + tag.len();
                self.newline = true;

                return header.check_flags(self.file, self.text).map(|()| body);
            }

            self.at = line_end + 1;
        }

        self.at = self.src.len();
        let end = Span::new(self.file, self.src.len(), self.src.len());
        let terminator = String::from_utf8_lossy(tag);
        let text = if self.src.ends_with(b"\n") {
            format!("{terminator}\n")
        } else {
            format!("\n{terminator}\n")
        };

        Err(self
            .unclosed_err(
                Code::LexUnterminatedString,
                start,
                "unterminated here-string",
            )
            .with_suggestion(
                Suggestion::insert(
                    format!("end the here-string at the end of the file with `{terminator}`"),
                    end,
                    text,
                    Applicability::MaybeIncorrect,
                )
                .with_action(format!("Insert `{terminator}`")),
            ))
    }
}
