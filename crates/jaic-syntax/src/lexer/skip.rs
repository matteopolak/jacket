//! A scan that steps over a procedure body without making tokens.
//!
//! The scan finds the end a token scan of the same text finds: the `}` that matches a body's
//! `{`. It reads strings, notes, here-strings and comments as the lexer
//! does, so a brace inside one does not count. Where the text is not what the lexer reads
//! without error (a string or comment that never closes, a note whose bracket does not close,
//! a here-string without its terminator) it returns `None`, so the caller lexes the text and
//! gets the lexer's own error. It does not check what the lexer checks inside a token (an
//! unknown escape, a number too large): that is found when the skipped text is lexed.
use std::ops::Range;

use super::here;
use super::punct::{P, match_punct};
use super::scan::{is_ident_char, is_ident_start, note_end};

/// A table of the bytes a scan stops at.
const fn stops(bytes: &[u8]) -> [bool; 256] {
    let mut table = [false; 256];
    let mut i = 0;

    while i < bytes.len() {
        table[bytes[i] as usize] = true;
        i += 1;
    }

    table
}

/// Bytes a body scan stops at: a brace, or the start of a string, note, comment or directive.
static BODY_STOPS: [bool; 256] = stops(b"{}\"@/#");

/// Where a body ends: the `}` that matches the `{` the scan began after.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BodyEnd {
    /// The byte offset of the `}`.
    pub close: usize,
    /// Whether a newline separates it from the token before it.
    pub newline: bool,
}

/// What a scan stopped at.
enum Hit {
    /// A punctuation token: where it starts, what it is, and whether a newline separates it
    /// from the token before it.
    Punct {
        at: usize,
        p: P,
        newline: bool,
    },
    /// A directive other than `#string`: the range of its name.
    Directive(Range<usize>),
    /// A here-string.
    HereString,
    /// A note.
    Note,
    /// The end of the text.
    End,
}

/// The scan state.
struct Scan<'a> {
    src: &'a [u8],
    at: usize,
    /// The end of the last token or comment seen: plain bytes run from here.
    seg: usize,
    /// A block comment with a newline in it, and nothing but blanks and comments since.
    carry: bool,
}

/// Whether `b` is a blank the lexer steps over between tokens (no-break space aside).
fn blank(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\r' | b'\n' | 0x0c | 0x0b)
}

impl<'a> Scan<'a> {
    fn new(src: &'a [u8], at: usize) -> Self {
        Self {
            src,
            at,
            seg: at,
            carry: false,
        }
    }

    /// `to` moved back over the blanks that end `from..to`, and whether one was a newline.
    fn trim(&self, from: usize, mut to: usize) -> (usize, bool) {
        let mut newline = false;

        while to > from {
            match self.src[to - 1] {
                b'\n' => newline = true,
                b if blank(b) => {}
                0xa0 if to - 1 > from && self.src[to - 2] == 0xc2 => to -= 1,
                _ => break,
            }

            to -= 1;
        }

        (to, newline)
    }

    /// Notes that a token or comment starts at `at`, so what came before it is plain bytes.
    /// Returns whether a newline separates the start from the token before.
    fn before_event(&mut self, at: usize) -> bool {
        let (end, newline) = self.trim(self.seg, at);

        if end == self.seg {
            return newline || self.carry;
        }

        self.carry = false;

        newline
    }

    /// A token ends at `end`.
    fn token(&mut self, end: usize) {
        self.carry = false;
        self.seg = end;
        self.at = end;
    }

    /// A comment ends at `end`.
    fn comment(&mut self, end: usize, newline: bool) {
        self.carry |= newline;
        self.seg = end;
        self.at = end;
    }

    /// Steps over plain bytes and the strings and comments among them, to the next token a
    /// caller counts. `None` when the text is not valid to the lexer.
    fn next(&mut self, stops: &[bool; 256]) -> Option<Hit> {
        let src = self.src;

        loop {
            let Some(found) = src[self.at..].iter().position(|&b| stops[b as usize]) else {
                self.before_event(src.len());
                self.at = src.len();

                return Some(Hit::End);
            };
            let at = self.at + found;
            let newline = self.before_event(at);

            match src[at] {
                b'"' => self.token(string_end(src, at + 1)?),
                b'@' if src.get(at + 1) == Some(&b'"') => {
                    self.token(string_end(src, at + 2)?);

                    return Some(Hit::Note);
                }
                b'@' => {
                    let end = note_end(src, at + 1).ok()?;
                    let quotes = src[at + 1..end]
                        .iter()
                        .fold(0usize, |n, &b| n + usize::from(b == b'"'));

                    if quotes % 2 == 1 {
                        return None;
                    }

                    self.token(end);

                    return Some(Hit::Note);
                }
                b'/' if src.get(at + 1) == Some(&b'/') => {
                    let end = src[at..]
                        .iter()
                        .position(|&b| b == b'\n')
                        .map_or(src.len(), |i| at + i);

                    self.comment(end, false);
                }
                b'/' if src.get(at + 1) == Some(&b'*') => {
                    let end = block_comment_end(src, at)?;

                    self.comment(end, src[at..end].contains(&b'\n'));
                }
                b'#' => {
                    let mut name = at + 1;

                    while matches!(src.get(name), Some(b' ' | b'\t')) {
                        name += 1;
                    }

                    if !src.get(name).copied().is_some_and(is_ident_start) {
                        self.at = at + 1;

                        continue;
                    }

                    let mut end = name;

                    while src.get(end).copied().is_some_and(is_ident_char) {
                        end += 1;
                    }

                    if &src[name..end] == b"string" {
                        self.token(here_string_end(src, end)?);

                        return Some(Hit::HereString);
                    }

                    self.token(end);

                    return Some(Hit::Directive(name..end));
                }
                b'/' => self.at = at + 1,
                b => {
                    let (len, p) = match_punct(&src[at..])?;

                    // `1.{` is the number `1.` and a brace: leave it to the lexer.
                    if b == b'.'
                        && matches!(p, P::DotBrace | P::DotBracket)
                        && at > 0
                        && src[at - 1].is_ascii_digit()
                    {
                        return None;
                    }

                    self.token(at + len);

                    return Some(Hit::Punct {
                        at,
                        p,
                        newline,
                    });
                }
            }
        }
    }
}

/// The offset just past the closing quote of a string whose body starts at `from`.
fn string_end(src: &[u8], from: usize) -> Option<usize> {
    let mut at = from;

    while at < src.len() {
        match src[at] {
            b'"' => return Some(at + 1),
            b'\\' => at += 2,
            _ => at += 1,
        }
    }

    None
}

/// The offset just past the `*/` that closes the block comment starting at `start`.
fn block_comment_end(src: &[u8], start: usize) -> Option<usize> {
    let mut at = start + 2;
    let mut depth = 1;

    while at < src.len() {
        if src[at] == b'/' && src.get(at + 1) == Some(&b'*') {
            depth += 1;
            at += 2;
        } else if src[at] == b'*' && src.get(at + 1) == Some(&b'/') {
            depth -= 1;
            at += 2;

            if depth == 0 {
                return Some(at);
            }
        } else {
            at += 1;
        }
    }

    None
}

/// The offset just past a here-string's terminator, for a `#string` whose name ends at `from`.
fn here_string_end(src: &[u8], from: usize) -> Option<usize> {
    let header = here::header(src, from);

    if header.tag.is_empty() {
        return None;
    }

    let tag = &src[header.tag];
    let mut at = header.end;

    while matches!(src.get(at), Some(b' ' | b'\t' | b'\r')) {
        at += 1;
    }

    if at < src.len() && src[at] != b'\n' {
        return None;
    }

    at += 1;

    while at < src.len() {
        let line_end = src[at..]
            .iter()
            .position(|&c| c == b'\n')
            .map_or(src.len(), |p| at + p);
        let line = &src[at..line_end];
        let indent = line
            .iter()
            .take_while(|&&c| c == b' ' || c == b'\t')
            .count();
        let trimmed = &line[indent..];

        if trimmed.starts_with(tag) && trimmed.get(tag.len()).is_none_or(|&c| !is_ident_char(c)) {
            return Some(at + indent + tag.len());
        }

        at = line_end + 1;
    }

    None
}

/// The `}` that matches a `{` that ends just before `from`. `None` when the text is not valid
/// to the lexer before then, when it holds `#import` and `imports` is false (a body that imports is read as it is
/// lexed, unless nothing of it is kept), or when the `}` is not there.
pub(crate) fn skip_body(src: &[u8], from: usize, imports: bool) -> Option<BodyEnd> {
    let mut scan = Scan::new(src, from);
    let mut depth = 0usize;

    loop {
        match scan.next(&BODY_STOPS)? {
            Hit::End => return None,
            Hit::Directive(name) if !imports && &src[name.start..name.end] == b"import" => {
                return None;
            }
            Hit::Punct {
                p: P::LBrace, ..
            } => depth += 1,
            Hit::Punct {
                p: P::RBrace,
                at,
                newline,
            } => {
                if depth == 0 {
                    return Some(BodyEnd {
                        close: at,
                        newline,
                    });
                }

                depth -= 1;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests;
