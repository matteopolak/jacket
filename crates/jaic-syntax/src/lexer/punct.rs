//! Punctuation tokens and their spellings.

/// A punctuation token. Each variant is documented with its spelling, and [`P::text`] gives it back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum P {
    // Multi-character punctuation, longest first in `PUNCT`.
    /// `<<<=`
    RotlAssign,
    /// `>>>=`
    RotrAssign,
    /// `---`
    Uninit,
    /// `&&=`
    AndAndAssign,
    /// `||=`
    OrOrAssign,
    /// `<<=`
    ShlAssign,
    /// `>>=`
    ShrAssign,
    /// `<<<`
    Rotl,
    /// `>>>`
    Rotr,
    /// `::`
    ColonColon,
    /// `:=`
    ColonEq,
    /// `->`
    Arrow,
    /// `=>`
    FatArrow,
    /// `..`
    DotDot,
    /// `.{`
    DotBrace,
    /// `.[`
    DotBracket,
    /// `.*`
    DotStar,
    /// `<<`
    Shl,
    /// `>>`
    Shr,
    /// `<=`
    Le,
    /// `>=`
    Ge,
    /// `==`
    EqEq,
    /// `!=`
    Ne,
    /// `&&`
    AndAnd,
    /// `||`
    OrOr,
    /// `+=`
    AddAssign,
    /// `-=`
    SubAssign,
    /// `*=`
    MulAssign,
    /// `/=`
    DivAssign,
    /// `%=`
    RemAssign,
    /// `&=`
    AndAssign,
    /// `|=`
    OrAssign,
    /// `^=`
    XorAssign,
    /// `$$`
    DollarDollar,
    /// `{`
    LBrace,
    /// `}`
    RBrace,
    /// `[`
    LBracket,
    /// `]`
    RBracket,
    /// `(`
    LParen,
    /// `)`
    RParen,
    /// `;`
    Semi,
    /// `,`
    Comma,
    /// `:`
    Colon,
    /// `.`
    Dot,
    /// `$`
    Dollar,
    /// ```
    Backtick,
    /// `+`
    Plus,
    /// `-`
    Minus,
    /// `*`
    Star,
    /// `/`
    Slash,
    /// `%`
    Percent,
    /// `=`
    Eq,
    /// `!`
    Bang,
    /// `<`
    Lt,
    /// `>`
    Gt,
    /// `|`
    Pipe,
    /// `&`
    Amp,
    /// `^`
    Caret,
    /// `~`
    Tilde,
    /// `?`
    Question,
}

pub(super) const INTEGER_TOO_BIG: &str =
    "integer literal is too big: integer literals must fit in 128 bits";

const PUNCT: &[(&str, P)] = &[
    ("<<<=", P::RotlAssign),
    (">>>=", P::RotrAssign),
    ("---", P::Uninit),
    ("&&=", P::AndAndAssign),
    ("||=", P::OrOrAssign),
    ("<<=", P::ShlAssign),
    (">>=", P::ShrAssign),
    ("<<<", P::Rotl),
    (">>>", P::Rotr),
    ("::", P::ColonColon),
    (":=", P::ColonEq),
    ("->", P::Arrow),
    ("=>", P::FatArrow),
    ("..", P::DotDot),
    (".{", P::DotBrace),
    (".[", P::DotBracket),
    (".*", P::DotStar),
    ("<<", P::Shl),
    (">>", P::Shr),
    ("<=", P::Le),
    (">=", P::Ge),
    ("==", P::EqEq),
    ("!=", P::Ne),
    ("&&", P::AndAnd),
    ("||", P::OrOr),
    ("+=", P::AddAssign),
    ("-=", P::SubAssign),
    ("*=", P::MulAssign),
    ("/=", P::DivAssign),
    ("%=", P::RemAssign),
    ("&=", P::AndAssign),
    ("|=", P::OrAssign),
    ("^=", P::XorAssign),
    ("$$", P::DollarDollar),
    ("{", P::LBrace),
    ("}", P::RBrace),
    ("[", P::LBracket),
    ("]", P::RBracket),
    ("(", P::LParen),
    (")", P::RParen),
    (";", P::Semi),
    (",", P::Comma),
    (":", P::Colon),
    (".", P::Dot),
    ("$", P::Dollar),
    ("`", P::Backtick),
    ("+", P::Plus),
    ("-", P::Minus),
    ("*", P::Star),
    ("/", P::Slash),
    ("%", P::Percent),
    ("=", P::Eq),
    ("!", P::Bang),
    ("<", P::Lt),
    (">", P::Gt),
    ("|", P::Pipe),
    ("&", P::Amp),
    ("^", P::Caret),
    ("~", P::Tilde),
    ("?", P::Question),
];

/// A `PUNCT` entry as the first four bytes of the text it matches, so a candidate is one masked
/// compare of a word instead of a call to `memcmp`.
#[derive(Clone, Copy)]
struct Candidate {
    mask: u32,
    bits: u32,
    len: u8,
    p: P,
}

/// The `PUNCT` entries grouped by their first byte, each group longest first (`PUNCT`'s order):
/// `entries` holds the groups one after another and `starts[b]..starts[b + 1]` is the group of
/// byte `b`.
struct ByFirst {
    starts: [u16; 257],
    entries: [Candidate; PUNCT.len()],
}

const BY_FIRST: ByFirst = by_first();

#[allow(
    clippy::disallowed_methods,
    reason = "packs source text bytes into a key, not program data"
)]
const fn by_first() -> ByFirst {
    let mut starts = [0u16; 257];
    let mut i = 0;

    // Count each first byte, then turn the counts into the start of each group.
    while i < PUNCT.len() {
        starts[PUNCT[i].0.as_bytes()[0] as usize + 1] += 1;
        i += 1;
    }

    let mut b = 0;

    while b < 256 {
        starts[b + 1] += starts[b];
        b += 1;
    }

    let blank = Candidate {
        mask: 0,
        bits: 0,
        len: 0,
        p: P::Question,
    };
    let mut entries = [blank; PUNCT.len()];
    let mut next = [0u16; 256];
    let mut i = 0;

    while i < PUNCT.len() {
        let bytes = PUNCT[i].0.as_bytes();
        let first = bytes[0] as usize;
        let (mut bits, mut mask) = ([0u8; 4], [0u8; 4]);
        let mut at = 0;

        while at < bytes.len() {
            bits[at] = bytes[at];
            mask[at] = 0xff;
            at += 1;
        }

        entries[(starts[first] + next[first]) as usize] = Candidate {
            mask: u32::from_le_bytes(mask),
            bits: u32::from_le_bytes(bits),
            len: bytes.len() as u8,
            p: PUNCT[i].1,
        };
        next[first] += 1;
        i += 1;
    }

    ByFirst {
        starts,
        entries,
    }
}

/// The longest punctuation `rest` starts with: its length in bytes and token.
#[allow(
    clippy::disallowed_methods,
    reason = "packs source text bytes into a key, not program data"
)]
#[inline(always)]
pub(super) fn match_punct(rest: &[u8]) -> Option<(usize, P)> {
    let first = *rest.first()?;
    let byte = |n: usize| u32::from(rest.get(n).copied().unwrap_or(0));
    let word = byte(0) | byte(1) << 8 | byte(2) << 16 | byte(3) << 24;
    let group =
        BY_FIRST.starts[first as usize] as usize..BY_FIRST.starts[first as usize + 1] as usize;

    BY_FIRST.entries[group]
        .iter()
        .find(|c| word & c.mask == c.bits)
        .map(|c| (usize::from(c.len), c.p))
}

/// Every punctuation spelling, longest first within each starting character: the table a
/// formatter's lexer must match (`crates/jaic/tests/formatter_lexer.rs` compares them).
pub fn spellings() -> impl Iterator<Item = &'static str> {
    PUNCT.iter().map(|(text, _)| *text)
}

impl P {
    /// The spelling in source.
    pub fn text(self) -> &'static str {
        PUNCT
            .iter()
            .find(|(_, p)| *p == self)
            .map(|(s, _)| *s)
            .unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::{PUNCT, match_punct};

    /// The longest spelling `rest` starts with, found by trying every one in table order.
    fn by_trying_each(rest: &[u8]) -> Option<(usize, super::P)> {
        PUNCT
            .iter()
            .find(|(text, _)| rest.starts_with(text.as_bytes()))
            .map(|&(text, p)| (text.len(), p))
    }

    #[test]
    fn every_spelling_matches_itself_before_any_text() {
        for &(text, p) in PUNCT {
            assert_eq!(
                match_punct(text.as_bytes()),
                Some((text.len(), p)),
                "{text}"
            );
            assert_eq!(
                match_punct(format!("{text} x").as_bytes()),
                Some((text.len(), p)),
                "{text}"
            );
        }
    }

    /// Strings of up to four punctuation characters, each against the table read in order: the
    /// grouping by first byte changes nothing.
    #[test]
    fn matching_agrees_with_trying_every_spelling() {
        let alphabet: Vec<u8> = b"<>=!&|+-*/%^.:{}[]()$`;,~?#@a1 ".to_vec();
        let mut text = Vec::new();

        fn visit(alphabet: &[u8], text: &mut Vec<u8>) {
            assert_eq!(match_punct(text), by_trying_each(text), "{text:?}");

            // Miri reads the two-character strings only: the longer ones take it minutes.
            if text.len()
                == if cfg!(miri) {
                    2
                } else {
                    4
                }
            {
                return;
            }

            for &c in alphabet {
                text.push(c);
                visit(alphabet, text);
                text.pop();
            }
        }

        visit(&alphabet, &mut text);
    }
}
