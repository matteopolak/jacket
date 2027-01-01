//! A scan that steps over a procedure body without making tokens.
//!
//! The scan finds the end a token scan of the same text finds: the `}` that matches a body's
//! `{`. It reads strings, notes, here-strings and comments as the lexer
//! does, so a brace inside one does not count. Where the text is not what the lexer reads
//! without error (a string or comment that never closes, a note whose bracket does not close,
//! a here-string without its terminator) it returns `None`, so the caller lexes the text and
//! gets the lexer's own error. It does not check what the lexer checks inside a token (an
//! unknown escape, a number too large): that is found when the skipped text is lexed.
mod marks;
mod outline;
#[cfg(test)]
mod outline_tests;

use std::ops::Range;

pub use self::outline::{
    ImportKind, Names, Outline, OutlineImport, Read, name_key, reads_are_inert,
};
use super::here;
use super::punct::{P, match_punct};
use super::scan::{is_ident_char, is_ident_start, note_end, word_end};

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
        /// Where the last token or the plain bytes before this one end.
        before: usize,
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
    /// Where the last token ends, comments not counted.
    last: usize,
}

/// Whether `b` is a blank the lexer steps over between tokens (no-break space aside).
#[inline]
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
            last: at,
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
        self.last = end;

        newline
    }

    /// A token ends at `end`.
    fn token(&mut self, end: usize) {
        self.carry = false;
        self.last = end;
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
            let Some(at) = next_stop(src, self.at, stops) else {
                self.before_event(src.len());
                self.at = src.len();

                return Some(Hit::End);
            };
            let newline = self.before_event(at);

            match src[at] {
                b'"' => self.token(string_end(src, at + 1)?),
                b'@' => {
                    self.token(note(src, at)?);

                    return Some(Hit::Note);
                }
                b'/' if src.get(at + 1) == Some(&b'/') => {
                    self.comment(line_end(src, at), false);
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

                    let end = word_end(src, name);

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

                    // `1.{` is the number `1.` and a brace: leave it to the lexer. A scan that does
                    // not stop at the `.` meets the brace.
                    let dot = match (b, p) {
                        (b'.', P::DotBrace | P::DotBracket) => Some(at),
                        (b'{' | b'[', _) if src[..at].ends_with(b".") => Some(at - 1),
                        _ => None,
                    };

                    if dot.is_some_and(|dot| ends_number(&src[..dot])) {
                        return None;
                    }

                    let before = self.last;

                    self.token(at + len);

                    return Some(Hit::Punct {
                        at,
                        p,
                        newline,
                        before,
                    });
                }
            }
        }
    }
}

/// Just past the note at `at`: `@name`, `@name(..)` or `@"text"`.
fn note(src: &[u8], at: usize) -> Option<usize> {
    if src.get(at + 1) == Some(&b'"') {
        return string_end(src, at + 2);
    }

    let end = note_end(src, at + 1).ok()?;
    let quotes = src[at + 1..end]
        .iter()
        .fold(0usize, |n, &b| n + usize::from(b == b'"'));

    (quotes % 2 == 0).then_some(end)
}

/// Whether `chunk` may hold a byte of `BODY_STOPS` or `NESTED_STOPS`. It looks at every byte, with
/// no early exit, so that it is compiled to vector instructions.
fn may_stop(chunk: &[u8; 16]) -> bool {
    chunk.iter().fold(0, |found, &b| {
        found
            | u8::from(b | 1 == b')')
            | u8::from(b | 1 == b'#')
            | u8::from(b | 0x20 == b'{')
            | u8::from(b | 0x20 == b'}')
            | u8::from(b == b'/')
            | u8::from(b == b'@')
    }) != 0
}

/// The offset of the first byte of `src` from `at` on that is in `stops`.
fn next_stop(src: &[u8], mut at: usize, stops: &[bool; 256]) -> Option<usize> {
    let quiet = !stops[b';' as usize];

    while quiet && let Some(chunk) = src[at..].first_chunk::<16>() {
        if may_stop(chunk)
            && let Some(found) = chunk.iter().position(|&b| stops[b as usize])
        {
            return Some(at + found);
        }

        at += chunk.len();
    }

    src[at..]
        .iter()
        .position(|&b| stops[b as usize])
        .map(|found| at + found)
}

/// The offset of the first `\n` of `src` from `at` on, or the end of the text. Comments are a third
/// of the library's text, so it looks at a chunk of bytes at a time: a loop over one with no early
/// exit is compiled to vector instructions.
pub(super) fn line_end(src: &[u8], at: usize) -> usize {
    let (chunks, _) = src[at..].as_chunks::<32>();
    let mut from = at;

    for chunk in chunks {
        if chunk
            .iter()
            .fold(0, |found, &b| found | u8::from(b == b'\n'))
            != 0
        {
            break;
        }

        from += chunk.len();
    }

    src[from..]
        .iter()
        .position(|&b| b == b'\n')
        .map_or(src.len(), |found| from + found)
}

/// Whether the word that `src` ends with is a number: `1`, but not `Vector4`.
fn ends_number(src: &[u8]) -> bool {
    src.last().is_some_and(u8::is_ascii_digit)
        && src
            .iter()
            .rev()
            .take_while(|&&b| is_ident_char(b))
            .last()
            .is_some_and(u8::is_ascii_digit)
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

        if trimmed.starts_with(tag) && word_end(trimmed, tag.len()) == tag.len() {
            return Some(at + indent + tag.len());
        }

        at = line_end + 1;
    }

    None
}

/// The `}` that matches a `{` that ends just before `from`. `None` when the text is not valid
/// to the lexer before then, when it holds a directive named in `reject` (a body that imports
/// is read as it is lexed, unless nothing of it is kept), or when the `}` is not there.
pub(crate) fn skip_body(src: &[u8], from: usize, reject: &[&str]) -> Option<BodyEnd> {
    let mut scan = Scan::new(src, from);
    let mut depth = 0usize;

    loop {
        match scan.next(&BODY_STOPS)? {
            Hit::End => return None,
            Hit::Directive(name)
                if reject
                    .iter()
                    .any(|r| r.as_bytes() == &src[name.start..name.end]) =>
            {
                return None;
            }
            Hit::Punct {
                p: P::LBrace, ..
            } => depth += 1,
            Hit::Punct {
                p: P::RBrace,
                at,
                newline,
                ..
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

/// Bytes a value scan stops at: the starts of what it counts (brackets and braces, `;`, `,`, and
/// the `.` of `.{` and `.[`), strings, notes, comments and directives.
static VALUE_STOPS: [bool; 256] = stops(b"(){}[];,.\"@/#");

/// Bytes a value scan stops at inside brackets, where a `;`, a `,` and a `.` end nothing.
static NESTED_STOPS: [bool; 256] = stops(b"(){}[]\"@/#");

/// Where the value after a `::` is, when it is one a parse can leave for later.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ValueEnd {
    /// The byte offsets of the start of the first token and the end of the last.
    pub start: usize,
    pub end: usize,
    /// Whether a newline separates the first token from the `::`.
    pub newline: bool,
    /// For an aggregate, whether a newline separates its closing `}` from the token before it.
    pub close_newline: bool,
}

/// Just past the `;` that is the next token after `at`, if one is.
pub(crate) fn semicolon_end(src: &[u8], at: usize) -> Option<usize> {
    let (next, _) = trivia_end(src, at);

    (src.get(next) == Some(&b';')).then_some(next + 1)
}

/// Steps over blanks and comments from `at` and returns where the next token starts and whether
/// a line ended on the way.
fn trivia_end(src: &[u8], mut at: usize) -> (usize, bool) {
    let mut newline = false;

    for _ in 0..=src.len() {
        match src.get(at) {
            Some(b'\n') => {
                newline = true;
                at += 1;
            }
            Some(&b) if blank(b) => at += 1,
            Some(0xc2) if src.get(at + 1) == Some(&0xa0) => at += 2,
            Some(b'/') if src.get(at + 1) == Some(&b'/') => {
                at = line_end(src, at);
            }
            Some(b'/') if src.get(at + 1) == Some(&b'*') => {
                let Some(end) = block_comment_end(src, at) else {
                    return (at, newline);
                };

                newline |= src[at..end].contains(&b'\n');
                at = end;
            }
            _ => return (at, newline),
        }
    }

    (at, newline)
}

/// Whether the token that follows the end of an aggregate's body, which starts at or after
/// `from`, ends the declaration: a `;`, a `}`, a note, the end of the text, or a name or
/// directive on a later line.
fn ends_declaration(src: &[u8], from: usize) -> bool {
    let (at, newline) = trivia_end(src, from);

    match src.get(at) {
        None | Some(b';' | b'}' | b'@') => true,
        Some(&b) if is_ident_start(b) => newline,
        Some(b'#') => {
            let mut name = at + 1;

            while matches!(src.get(name), Some(b' ' | b'\t')) {
                name += 1;
            }

            src.get(name).copied().is_some_and(is_ident_start)
                && newline
                && !src[name..].starts_with(b"string")
                // A struct's `#modify` may be written after its body.
                && !src[name..].starts_with(b"modify")
        }
        _ => false,
    }
}

/// Finds the end of the value that starts at the first token after `from` (just past a `::`),
/// without making its tokens: up to the `;` that ends it, or for an `aggregate` (a `struct`,
/// `union` or `enum`) the `}` that closes its body. It finds what a token scan of the same text
/// finds, and declines (`None`) wherever that scan would not defer the value or the text is not
/// one the lexer reads without error:
///
/// - a `,` or a note outside brackets, a `{` outside brackets unless the value is an aggregate,
///   and a here-string;
/// - a directive in `reject`, anywhere, or in `suffix`, outside brackets;
/// - an aggregate followed by something other than the end of its declaration.
pub(crate) fn skip_value(
    src: &[u8],
    from: usize,
    aggregate: bool,
    reject: &[&str],
    suffix: &[&str],
) -> Option<ValueEnd> {
    let (start, newline) = trivia_end(src, from);
    let (end, close_newline) = value_end(src, start, 0, aggregate, reject, suffix)?;

    (end > start).then_some(ValueEnd {
        start,
        end,
        newline,
        close_newline,
    })
}

/// [`skip_value`] for a value that is not an aggregate, `depth` brackets into it: where it ends,
/// when what is left of it starts at `from`, just past a token.
pub(crate) fn skip_rest_of_value(
    src: &[u8],
    from: usize,
    depth: usize,
    reject: &[&str],
    suffix: &[&str],
) -> Option<usize> {
    value_end(src, from, depth, false, reject, suffix).map(|(end, _)| end)
}

/// The end of the value whose text from `from` is `depth` brackets deep, and for an aggregate
/// whether a line ends before its `}`.
fn value_end(
    src: &[u8],
    from: usize,
    mut depth: usize,
    aggregate: bool,
    reject: &[&str],
    suffix: &[&str],
) -> Option<(usize, bool)> {
    let mut scan = Scan::new(src, from);

    loop {
        let stops = if depth == 0 {
            &VALUE_STOPS
        } else {
            &NESTED_STOPS
        };

        match scan.next(stops)? {
            Hit::End | Hit::HereString => return None,
            Hit::Note if depth == 0 => return None,
            Hit::Note => {}
            Hit::Directive(name) => {
                let name = &src[name];

                if reject.iter().any(|r| r.as_bytes() == name)
                    || (depth == 0 && suffix.iter().any(|r| r.as_bytes() == name))
                {
                    return None;
                }
            }
            Hit::Punct {
                p,
                at,
                before,
                newline: close_newline,
            } => match p {
                P::LParen | P::LBracket | P::DotBracket | P::DotBrace => depth += 1,
                P::LBrace if depth == 0 && !aggregate => return None,
                P::LBrace => depth += 1,
                P::RParen | P::RBracket => depth = depth.checked_sub(1)?,
                P::RBrace => {
                    depth = depth.checked_sub(1)?;

                    if depth == 0 && aggregate {
                        return ends_declaration(src, at + 1).then_some((at + 1, close_newline));
                    }
                }
                P::Semi if depth == 0 => return (!aggregate).then_some((before, false)),
                P::Comma if depth == 0 => return None,
                _ => {}
            },
        }
    }
}

/// Bytes an identifier scan stops at: the starts of strings, notes, comments and directives, and
/// the `\` that joins the parts of an identifier.
static WORD_STOPS: [bool; 256] = stops(b"\"@/#\\");

/// How often each identifier is written in `text`, as the tokens of a lexing of it count them,
/// found without making any. Identifiers in strings, comments, notes, directives and
/// here-strings are not counted, nor are the words of a number.
///
/// `None` where the text is not one the scan can follow: not valid to the lexer (a string or
/// comment that never closes), or an identifier written with a `\` in it, which the lexer
/// joins. The caller lexes it then.
///
/// ```
/// use jaic_syntax::lexer::identifier_counts;
///
/// let counts = identifier_counts("a :: b + a; // a\nc := \"b\" + 0x1f;").unwrap();
/// let count = |word| counts.iter().find(|(w, _)| *w == word).map(|&(_, n)| n);
///
/// assert_eq!(count("a"), Some(2));
/// assert_eq!(count("b"), Some(1));
/// assert_eq!(count("x1f"), None);
///
/// // A number ends where a name starts.
/// let counts = identifier_counts("add.2d 1e5, 0x1f;").unwrap();
///
/// let mut words: Vec<&str> = counts.iter().map(|c| c.0).collect();
///
/// words.sort_unstable();
/// assert_eq!(words, ["add", "d"]);
/// ```
#[must_use]
pub fn identifier_counts(text: &str) -> Option<Vec<(&str, usize)>> {
    let src = text.as_bytes();
    let mut counts = WordCounts::default();
    let mut words = |from: usize, to: usize| {
        let mut at = from;

        while at < to {
            if !is_ident_char(src[at]) {
                at += 1;
                continue;
            }

            // A no-break space (U+00A0) before a word is a space, as the lexer reads it.
            if src[at..to].starts_with(&[0xc2, 0xa0]) {
                at += 2;
                continue;
            }

            let end = word_end(&src[..to], at);

            // A word that starts with a digit is a number, maybe with a name after it.
            if !src[at].is_ascii_digit() {
                counts.add(&text[at..end]);
            } else if let Some(name) = name_after_number(&text[at..end]) {
                counts.add(name);
            }

            at = end;
        }
    };
    // The byte order mark and a `#!` line are no tokens.
    let mut start = if src.starts_with(&[0xEF, 0xBB, 0xBF]) {
        3
    } else {
        0
    };

    if src[start..].starts_with(b"#!") {
        start = src[start..]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(src.len(), |i| start + i);
    }

    let (mut plain, mut at) = (start, start);

    while let Some(found) = src[at..].iter().position(|&b| WORD_STOPS[b as usize]) {
        let stop = at + found;

        match src[stop] {
            b'\\' => return None,
            b'"' => {
                words(plain, stop);
                at = string_end(src, stop + 1)?;
                plain = at;
            }
            b'@' => {
                words(plain, stop);
                at = if src.get(stop + 1) == Some(&b'"') {
                    string_end(src, stop + 2)?
                } else {
                    let end = note_end(src, stop + 1).ok()?;

                    let quotes = src[stop + 1..end]
                        .iter()
                        .fold(0usize, |n, &b| n + usize::from(b == b'"'));

                    if quotes % 2 == 1 {
                        return None;
                    }

                    end
                };
                plain = at;
            }
            b'/' if src.get(stop + 1) == Some(&b'/') => {
                words(plain, stop);
                at = src[stop..]
                    .iter()
                    .position(|&b| b == b'\n')
                    .map_or(src.len(), |i| stop + i);
                plain = at;
            }
            b'/' if src.get(stop + 1) == Some(&b'*') => {
                words(plain, stop);
                at = block_comment_end(src, stop)?;
                plain = at;
            }
            b'#' => {
                let mut name = stop + 1;

                while matches!(src.get(name), Some(b' ' | b'\t')) {
                    name += 1;
                }

                if !src.get(name).copied().is_some_and(is_ident_start) {
                    at = stop + 1;
                    continue;
                }

                words(plain, stop);
                let end = word_end(src, name);

                at = if &src[name..end] == b"string" {
                    here_string_end(src, end)?
                } else {
                    end
                };
                plain = at;
            }
            _ => at = stop + 1,
        }
    }

    words(plain, src.len());

    Some(counts.into_vec())
}

/// Words and how often each was added, in a table that probes a hash of the bytes: a file
/// holds some fifty thousand words of a few thousand kinds, and each costs one probe.
#[derive(Default)]
struct WordCounts<'a> {
    /// A power of two long, or empty. A slot holds the hash, the word and its count.
    slots: Vec<(u64, &'a str, usize)>,
    kinds: usize,
}

impl<'a> WordCounts<'a> {
    fn add(&mut self, word: &'a str) {
        if (self.kinds + 1) * 2 > self.slots.len() {
            self.grow();
        }

        let hash = word_hash(word.as_bytes());
        let mask = self.slots.len() - 1;
        let mut at = (hash >> 24) as usize & mask;

        loop {
            let slot = &mut self.slots[at];

            if slot.2 == 0 {
                *slot = (hash, word, 1);
                self.kinds += 1;

                return;
            }

            if slot.0 == hash && slot.1 == word {
                slot.2 += 1;

                return;
            }

            at = (at + 1) & mask;
        }
    }

    fn grow(&mut self) {
        let old = std::mem::take(&mut self.slots);

        self.slots = vec![(0, "", 0); (old.len() * 2).max(1024)];
        let mask = self.slots.len() - 1;

        for slot in old.into_iter().filter(|slot| slot.2 != 0) {
            let mut at = (slot.0 >> 24) as usize & mask;

            while self.slots[at].2 != 0 {
                at = (at + 1) & mask;
            }

            self.slots[at] = slot;
        }
    }

    fn into_vec(self) -> Vec<(&'a str, usize)> {
        self.slots
            .into_iter()
            .filter(|slot| slot.2 != 0)
            .map(|(_, word, n)| (word, n))
            .collect()
    }
}

/// A hash of `bytes`: eight at a time, multiplied and folded in.
fn word_hash(bytes: &[u8]) -> u64 {
    const K: u64 = 0x517c_c1b7_2722_0a95;

    let mut hash = bytes.len() as u64;
    let (chunks, rest) = bytes.as_chunks::<8>();

    for chunk in chunks {
        let word = chunk.iter().fold(0u64, |word, &b| word << 8 | u64::from(b));

        hash = (hash.rotate_left(5) ^ word).wrapping_mul(K);
    }

    let mut tail = 0u64;

    for &b in rest {
        tail = tail << 8 | u64::from(b);
    }

    (hash.rotate_left(5) ^ tail).wrapping_mul(K)
}

#[cfg(test)]
mod tests;

/// The value of a `NAME :: value;` found in the text.
pub(crate) struct ConstantText {
    pub value: ValueEnd,
    /// Just past the `;`, or past the `}` of an aggregate with none after it.
    pub end: usize,
    /// Whether the value is a procedure with a body.
    pub procedure: bool,
}

/// Whether the first word at or after `from` starts the value of a `struct`, `union` or `enum`.
pub(crate) fn starts_aggregate(src: &[u8], from: usize) -> bool {
    let rest = src.get(from..).unwrap_or_default();
    let Some(at) = rest.iter().position(|b| !b.is_ascii_whitespace()) else {
        return false;
    };

    // Nearly every value starts with another letter.
    matches!(rest[at], b's' | b'u' | b'e')
        && matches!(
            &rest[at..word_end(rest, at)],
            b"struct" | b"union" | b"enum" | b"enum_flags"
        )
}

/// Where the `::` after the name that ends at `name_end` ends, when only blanks stand between.
pub(crate) fn colons_end(src: &[u8], name_end: usize) -> Option<usize> {
    let at = spaces_end(src, name_end);

    src[at..].starts_with(b"::").then_some(at + 2)
}

/// The value after the `::` that ends at `from`, and the `;` after it. `None` where
/// [`skip_value`] and [`procedure_end`] decline.
pub(crate) fn constant_text(
    src: &[u8],
    from: usize,
    reject: &[&str],
    suffix: &[&str],
) -> Option<ConstantText> {
    let (start, newline) = trivia_end(src, from);

    if src.get(start) == Some(&b'(')
        && let Some(close) = procedure_end(src, start, reject, suffix)
    {
        let end = semicolon_end(src, close).unwrap_or(close);

        return Some(ConstantText {
            value: ValueEnd {
                start,
                end: close,
                newline,
                close_newline: false,
            },
            end,
            procedure: true,
        });
    }

    let aggregate = starts_aggregate(src, from);
    let value = skip_value(src, from, aggregate, reject, suffix)?;
    let end = match semicolon_end(src, value.end) {
        Some(end) => end,
        // A note here is the declaration's own, where one after a `;` is the statement's.
        None if aggregate && src.get(trivia_end(src, value.end).0) != Some(&b'@') => value.end,
        None => return None,
    };

    Some(ConstantText {
        value,
        end,
        procedure: false,
    })
}

/// Just past the body of the procedure whose parameters open at `from`: `(a: int) -> int { ... }`.
/// `None` for a value of another shape, one that holds a directive in `reject`, or one in `suffix`
/// outside its brackets, and one with a note of its own.
fn procedure_end(src: &[u8], from: usize, reject: &[&str], suffix: &[&str]) -> Option<usize> {
    let mut scan = Scan::new(src, from);
    let mut depth = 0usize;

    loop {
        let stops = if depth == 0 {
            &VALUE_STOPS
        } else {
            &NESTED_STOPS
        };

        match scan.next(stops)? {
            Hit::End | Hit::HereString => return None,
            Hit::Note if depth == 0 => return None,
            Hit::Note => {}
            Hit::Directive(name) => {
                let name = &src[name];

                if reject.iter().any(|r| r.as_bytes() == name)
                    || (depth == 0 && suffix.iter().any(|r| r.as_bytes() == name))
                {
                    return None;
                }
            }
            Hit::Punct {
                p,
                at,
                ..
            } => match p {
                P::LBrace if depth == 0 => {
                    let close = skip_body(src, at + 1, reject)?.close + 1;
                    let next = src.get(trivia_end(src, close).0);

                    return (next != Some(&b'@') && ends_declaration(src, close)).then_some(close);
                }
                P::LParen | P::LBracket | P::DotBracket | P::DotBrace | P::LBrace => depth += 1,
                P::RParen | P::RBracket | P::RBrace => depth = depth.checked_sub(1)?,
                P::Semi if depth == 0 => return None,
                _ => {}
            },
        }
    }
}

/// The start of a layout check's condition in the text.
const LAYOUT_CHECK: &[u8] = b"#assert(";

/// The name the lexer reads after the digits of `word`, as the `d` of `add.2d`.
fn name_after_number(word: &str) -> Option<&str> {
    if ["0x", "0X", "0b", "0B", "0h", "0H"]
        .iter()
        .any(|prefix| word.starts_with(prefix))
    {
        return None;
    }

    let name = word.trim_start_matches(|c: char| c.is_ascii_digit() || c == '_');
    // `1e5`, and the `1e` of `1e-5`, are one number.
    let exponent = name
        .strip_prefix(['e', 'E'])
        .is_some_and(|rest| rest.bytes().all(|b| b.is_ascii_digit() || b == b'_'));

    (!name.is_empty() && !exponent).then_some(name)
}

/// The most digits of a number that every integer type of 64 bits holds.
const PLAIN_DIGITS: usize = 18;

/// Where the parts of a layout check are in the text.
pub(crate) struct LayoutCheck {
    /// `size_of`, `align_of` or `offset_of`.
    pub function: Range<usize>,
    pub ty: Range<usize>,
    /// The member of an `offset_of`, without the quotes when it is a string.
    pub member: Option<Range<usize>>,
    /// Whether the member is written `"a"` after a comma instead of `.a`.
    pub quoted: bool,
    /// Just past the `)` of the call.
    pub call_end: usize,
    pub number: Range<usize>,
    /// Just past the `)` of the condition.
    pub close: usize,
    /// Just past the `;`.
    pub end: usize,
}

/// The statement at `at` when it is a check of a type's layout, written on one line as the
/// bindings write them: `#assert(size_of(T) == 8);`, `align_of(T)`, `offset_of(T, "a")` or
/// `offset_of(T.a)`.
/// Anything else, and any name that is a reserved word, is `None`: the parse of what this finds
/// has no error to report.
pub(crate) fn layout_check(text: &str, at: usize) -> Option<LayoutCheck> {
    let src = text.as_bytes();
    let from = at + LAYOUT_CHECK.len();
    let expect = |at: usize, what: &[u8]| {
        let at = spaces_end(src, at);

        src[at..].starts_with(what).then_some(at + what.len())
    };
    let name = |at: usize| {
        let end = word_end(src, at);

        (end > at && !src[at].is_ascii_digit() && !is_reserved(&text[at..end])).then_some(end)
    };

    if !src[at..].starts_with(LAYOUT_CHECK) {
        return None;
    }

    let call = [&b"size_of("[..], b"align_of(", b"offset_of("]
        .into_iter()
        .find(|call| src[from..].starts_with(call))?;
    let ty = from + call.len()..name(from + call.len())?;
    let (member, quoted) = match src.get(ty.end) {
        Some(b'.') => (Some(ty.end + 1..name(ty.end + 1)?), false),
        Some(b',') => {
            let from = expect(ty.end + 1, b"\"")?;

            (Some(from..name(from)?), true)
        }
        _ => (None, false),
    };
    let arguments = match &member {
        Some(member) if quoted => src[member.end..]
            .starts_with(b"\"")
            .then_some(member.end + 1)?,
        Some(member) => member.end,
        None => ty.end,
    };
    let call_end = expect(arguments, b")")?;
    let number = spaces_end(src, expect(call_end, b"==")?);
    let digits = src[number..]
        .iter()
        .take_while(|b| b.is_ascii_digit())
        .count();

    if !(1..=PLAIN_DIGITS).contains(&digits) {
        return None;
    }

    let number = number..number + digits;
    let close = expect(number.end, b")")?;

    Some(LayoutCheck {
        // Without its `(`.
        function: from..ty.start - 1,
        ty,
        member,
        quoted,
        call_end,
        number,
        close,
        end: expect(close, b";")?,
    })
}

/// The name of the type a layout check measures, in the text of its condition as
/// [`layout_check`] finds it.
pub(crate) fn measured_type(condition: &str) -> &str {
    let after = condition
        .bytes()
        .enumerate()
        .filter(|&(_, b)| b == b'(')
        .nth(1)
        .map_or(condition.len(), |(at, _)| at + 1);
    let name = &condition[after..];

    &name[..word_end(name.as_bytes(), 0)]
}

/// Whether `name` is a reserved word, all of which start with a small letter.
pub(super) fn is_reserved(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase()) && crate::lexicon::is_reserved(name)
}

/// Steps over spaces and tabs from `at`.
fn spaces_end(src: &[u8], at: usize) -> usize {
    at + src[at..]
        .iter()
        .take_while(|&&b| matches!(b, b' ' | b'\t'))
        .count()
}
