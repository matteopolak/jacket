//! Splits Jai source text into the pieces a reader colours: comments, strings, numbers,
//! directives, notes, keywords and built-in types. The terminal renderer and the docs site
//! both colour code from these pieces, each with its own palette.
//!
//! It reads one token at a time with no state between them, so it suits a line or a short
//! example. A line that follows others in a file asks [`open_comment_depth`] how many block
//! comments are open at its start and reads its pieces with [`pieces_in_comment`].
use crate::lexicon::{Lexeme, classify};

/// What a piece of source is to a reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `// line` and `/* block */` comments.
    Comment,
    /// A string literal, quotes included.
    Str,
    /// `#name`.
    Directive,
    /// `@name`.
    Note,
    /// A number, with its suffix letters and underscores.
    Number,
    /// A reserved word other than a compiler function: `for`, `struct`, `true`.
    Keyword,
    /// A built-in type: `int`, `string`.
    Type,
    /// Any other name, compiler functions included.
    Word,
    /// One character of punctuation or space.
    Other,
}

fn ident_start(c: char) -> bool {
    c.is_alphabetic() || c == '_'
}

fn ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The token of `code` that starts at byte `start` (a character boundary before the end):
/// where it ends and what it is. A comment or string left open runs to the end of `code`.
///
/// ```
/// use jaic_syntax::highlight::{Kind, token};
///
/// assert_eq!(token("x := 10;", 5), (7, Kind::Number));
/// assert_eq!(token("while x", 0), (5, Kind::Keyword));
/// ```
pub fn token(code: &str, start: usize) -> (usize, Kind) {
    let rest = &code[start..];
    let mut chars = rest.chars();
    let c = chars.next().unwrap_or(' ');
    let next = chars.next();
    let after = |c: char| start + c.len_utf8();
    let run = |from: usize, pred: fn(char) -> bool| {
        from + code[from..]
            .find(|c: char| !pred(c))
            .unwrap_or(code.len() - from)
    };

    match (c, next) {
        ('/', Some('/')) => (
            rest.find('\n').map_or(code.len(), |n| start + n),
            Kind::Comment,
        ),
        ('/', Some('*')) => {
            // Block comments nest; one left open runs to the end.
            let bytes = rest.as_bytes();
            let (mut i, mut depth) = (0, 0);

            while i < bytes.len() {
                match (bytes[i], bytes.get(i + 1)) {
                    (b'/', Some(b'*')) => {
                        depth += 1;
                        i += 2;
                    }
                    (b'*', Some(b'/')) => {
                        depth -= 1;
                        i += 2;

                        if depth == 0 {
                            break;
                        }
                    }
                    _ => i += 1,
                }
            }

            (start + i.min(bytes.len()), Kind::Comment)
        }
        ('"', _) => {
            let mut escaped = false;

            for (i, c) in rest.char_indices().skip(1) {
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == '"' {
                    return (start + i + 1, Kind::Str);
                }
            }

            (code.len(), Kind::Str)
        }
        ('#' | '@', Some(d)) if ident_start(d) => (
            run(after(c), ident_char),
            if c == '#' {
                Kind::Directive
            } else {
                Kind::Note
            },
        ),
        (c, _) if c.is_ascii_digit() => {
            let mut end = start;

            for (i, c) in rest.char_indices() {
                if !(c.is_ascii_alphanumeric() || c == '_' || c == '.') {
                    break;
                }

                // `1..3` is a range, not a number with dots.
                if c == '.' && rest[i + 1..].starts_with('.') {
                    break;
                }

                end = start + i + c.len_utf8();
            }

            (end, Kind::Number)
        }
        (c, _) if ident_start(c) => {
            let end = run(after(c), ident_char);
            let kind = match classify(&code[start..end]) {
                Lexeme::Keyword => Kind::Keyword,
                Lexeme::Type => Kind::Type,
                Lexeme::Intrinsic | Lexeme::Plain => Kind::Word,
            };

            (end, kind)
        }
        (c, _) => (after(c), Kind::Other),
    }
}

/// The pieces of `code` in order, as byte ranges with their kind. Together they cover all of it.
///
/// ```
/// use jaic_syntax::highlight::{Kind, pieces};
///
/// let kinds: Vec<Kind> = pieces("if x // hi").into_iter().map(|p| p.2).collect();
///
/// assert_eq!(kinds[0], Kind::Keyword);
/// assert_eq!(*kinds.last().unwrap(), Kind::Comment);
/// ```
pub fn pieces(code: &str) -> Vec<(usize, usize, Kind)> {
    let mut out = Vec::new();
    let mut at = 0;

    while at < code.len() {
        let (end, kind) = token(code, at);

        out.push((at, end, kind));
        at = end;
    }

    out
}

/// How many block comments are still open at byte `at` of `text`, where a line starts.
///
/// ```
/// use jaic_syntax::highlight::open_comment_depth;
///
/// assert_eq!(open_comment_depth("a /* b\nc", 7), 1);
/// assert_eq!(open_comment_depth("a /* b */\nc", 10), 0);
/// ```
pub fn open_comment_depth(text: &str, at: usize) -> usize {
    let before = &text[..at];

    if !before.contains("/*") {
        return 0;
    }

    match pieces(before).last() {
        Some(&(from, to, Kind::Comment)) if before[from..to].starts_with("/*") => {
            let piece = &before[from..to];

            (piece.matches("/*").count()).saturating_sub(piece.matches("*/").count())
        }
        _ => 0,
    }
}

/// `pieces` of a line that starts inside `depth` open block comments.
///
/// ```
/// use jaic_syntax::highlight::{Kind, pieces_in_comment};
///
/// let kinds: Vec<Kind> = pieces_in_comment("while */ x", 1)
///     .into_iter()
///     .map(|p| p.2)
///     .collect();
///
/// assert_eq!(kinds[0], Kind::Comment);
/// assert_eq!(*kinds.last().unwrap(), Kind::Word);
/// ```
pub fn pieces_in_comment(code: &str, depth: usize) -> Vec<(usize, usize, Kind)> {
    if depth == 0 {
        return pieces(code);
    }

    let lead = "/*".repeat(depth);
    let joined = format!("{lead}{code}");
    let mut out = Vec::new();

    for (a, b, kind) in pieces(&joined) {
        if b > lead.len() {
            out.push((a.max(lead.len()) - lead.len(), b - lead.len(), kind));
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(code: &str) -> Vec<(&str, Kind)> {
        pieces(code)
            .into_iter()
            .map(|(a, b, k)| (&code[a..b], k))
            .filter(|p| p.1 != Kind::Other)
            .collect()
    }

    #[test]
    fn pieces_classify_each_token() {
        assert_eq!(
            kinds("p: int = 1..2; #run f(\"a\\\"b\") @note // end"),
            [
                ("p", Kind::Word),
                ("int", Kind::Type),
                ("1", Kind::Number),
                ("2", Kind::Number),
                ("#run", Kind::Directive),
                ("f", Kind::Word),
                ("\"a\\\"b\"", Kind::Str),
                ("@note", Kind::Note),
                ("// end", Kind::Comment),
            ]
        );
    }

    #[test]
    fn nested_and_open_comments_and_strings_run_on() {
        assert_eq!(
            kinds("/* a /* b */ c */ for"),
            [("/* a /* b */ c */", Kind::Comment), ("for", Kind::Keyword)]
        );
        assert_eq!(
            kinds("x /* open"),
            [("x", Kind::Word), ("/* open", Kind::Comment)]
        );
        assert_eq!(kinds("\"open é"), [("\"open é", Kind::Str)]);
    }

    #[test]
    fn pieces_cover_the_text() {
        let code = "é := \"é\"; // é";
        let joined: String = pieces(code).iter().map(|&(a, b, _)| &code[a..b]).collect();

        assert_eq!(joined, code);
    }
}
