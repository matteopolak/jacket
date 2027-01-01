//! Tokenizer. Keywords are ordinary identifiers; the parser gives them meaning.
mod api;
mod conditions;
mod float_const;
mod floats;
mod here;
mod mark;
mod note;
mod platform_skip;
#[cfg(test)]
mod platform_tests;
mod punct;
mod quote;
mod raw_if;
mod relex;
#[cfg(test)]
mod relex_tests;
mod scan;
pub(crate) mod skip;
mod statement;
pub use skip::{
    ImportKind, Names, Outline, OutlineImport, Read, identifier_counts, name_key, reads_are_inert,
};
mod value_map;

use std::sync::Arc;

pub use self::api::{
    ARCHITECTURE_TAGS, CPU_TAGS, Comment, CommentKind, Lexed, OS_TAGS, PlatformTarget, Tokens, lex,
    lex_for_target, lex_ide, lex_ide_line_strings, lex_stoppable, lex_with_trivia, lexed_bytes,
    lexical_regions,
};
pub(crate) use self::api::{LazyLexer, lex_within};
pub use self::float_const::FloatConst;
pub use self::floats::{FloatLiteralPrecision, float_literal_precision, has_big_float32_exponent};
pub use self::here::{LANGUAGE_TAGS, here_string_tag, names_language};
pub use self::punct::{P, spellings as punctuation_spellings};
pub use self::quote::{QuoteMode, quote, quote_bytes};
pub use self::relex::{Relexed, Splice, relex};
pub use self::scan::STOP_POLL_TOKENS;
pub(crate) use self::scan::is_ident_char;
pub(crate) use self::statement::ValueRules;
pub use self::value_map::string_value_map;
use crate::ast::Int128;
use crate::intern::Sym;
use crate::source::Span;

/// Which entry of a [`Literals`] table a token's value is. The table is the one of the same
/// [`TokenList`]; which of its four lists is read follows from the token's kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Lit(u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// A token's kind and payload. The payload is a symbol, a punctuation mark or, for the literals
/// too large to carry, a [`Lit`] that [`Literals`] resolves, so a token stays small.
pub enum Tok {
    Ident(Sym),
    /// `#name`, stored without the hash.
    Directive(Sym),
    /// `@name` or `@"text"`, stored without the at-sign.
    Note(Lit),
    /// Every literal the lexer accepts fits 128 bits (a larger one is `LexIntegerTooBig`).
    Int(Lit),
    Float(Lit),
    Str(Lit),
    Punct(P),
    /// A whole statement `NAME :: value;` of a library file, whose value is not lexed
    /// ([`Literals::constant`]). Only the lexer a library file's parse drives makes one.
    Constant(Lit),
    /// A whole statement `#assert(size_of(T) == 8);` of a library file, or another check of a
    /// type's layout. Only the lexer a library file's parse drives makes one.
    LayoutCheck,
    Eof,
}

impl Tok {
    /// The name of a directive token, without the `#`.
    pub fn directive(&self) -> Option<&str> {
        match self {
            Tok::Directive(name) => Some(name.as_str()),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
/// A token with its place in the source.
pub struct Token {
    pub tok: Tok,
    pub span: Span,
    /// True when a newline separates this token from the previous one.
    pub newline_before: bool,
}

/// A `NAME :: value;` that [`Tok::Constant`] stands for.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ConstantStatement {
    pub(crate) name: Sym,
    pub(crate) name_end: u32,
    /// From the value's first token to its last.
    pub(crate) start: u32,
    pub(crate) end: u32,
    /// Whether a line ends between `::` and the value.
    pub(crate) newline: bool,
    /// Whether the value is a procedure with a body.
    pub(crate) procedure: bool,
}

/// The values of the literal tokens of one lexing: the integers, floats, strings and notes,
/// each in the order the lexer met it. A token holds a [`Lit`] index instead of the value.
#[derive(Clone, Debug, Default)]
pub struct Literals {
    ints: Vec<Int128>,
    floats: Vec<FloatConst>,
    strs: Vec<Arc<[u8]>>,
    notes: Vec<Arc<str>>,
    constants: Vec<ConstantStatement>,
}

/// How many values of each kind a [`Literals`] holds.
pub(crate) type LiteralLens = [u32; 5];

impl Literals {
    fn next<T>(list: &mut Vec<T>, value: T) -> Lit {
        let at = list.len();

        list.push(value);
        Lit(at as u32)
    }

    pub(crate) fn add_int(&mut self, value: Int128) -> Lit {
        Self::next(&mut self.ints, value)
    }

    pub(crate) fn add_float(&mut self, value: FloatConst) -> Lit {
        Self::next(&mut self.floats, value)
    }

    pub(crate) fn add_str(&mut self, value: Vec<u8>) -> Lit {
        Self::next(&mut self.strs, value.into())
    }

    pub(crate) fn add_note(&mut self, value: Arc<str>) -> Lit {
        Self::next(&mut self.notes, value)
    }

    pub(crate) fn add_constant(&mut self, value: ConstantStatement) -> Lit {
        Self::next(&mut self.constants, value)
    }

    /// The statement of a [`Tok::Constant`].
    pub(crate) fn constant(&self, lit: Lit) -> ConstantStatement {
        self.constants[lit.0 as usize]
    }

    /// How many values of each kind there are: `ints`, `floats`, `strs`, `notes`, `constants`.
    pub(crate) fn lens(&self) -> LiteralLens {
        [
            self.ints.len() as u32,
            self.floats.len() as u32,
            self.strs.len() as u32,
            self.notes.len() as u32,
            self.constants.len() as u32,
        ]
    }

    /// Drops the values made after `lens` was taken (the tokens that held them are gone).
    pub(crate) fn truncate(&mut self, lens: LiteralLens) {
        self.ints.truncate(lens[0] as usize);
        self.floats.truncate(lens[1] as usize);
        self.strs.truncate(lens[2] as usize);
        self.notes.truncate(lens[3] as usize);
        self.constants.truncate(lens[4] as usize);
    }

    /// Takes `other`'s values, and moves the literal kinds of `tokens` (a lexing that made
    /// `other`) to where they now are, so the tokens can join another lexing's.
    pub(crate) fn append(&mut self, mut other: Literals, tokens: &mut [Token]) {
        let [ints, floats, strs, notes, constants] = self.lens();

        for token in tokens {
            match &mut token.tok {
                Tok::Int(lit) => lit.0 += ints,
                Tok::Float(lit) => lit.0 += floats,
                Tok::Str(lit) => lit.0 += strs,
                Tok::Note(lit) => lit.0 += notes,
                Tok::Constant(lit) => lit.0 += constants,
                _ => {}
            }
        }

        self.ints.append(&mut other.ints);
        self.floats.append(&mut other.floats);
        self.strs.append(&mut other.strs);
        self.notes.append(&mut other.notes);
        self.constants.append(&mut other.constants);
    }

    /// The value of an [`Tok::Int`].
    pub fn int(&self, lit: Lit) -> Int128 {
        self.ints[lit.0 as usize]
    }

    /// The value of a [`Tok::Float`].
    pub fn float(&self, lit: Lit) -> &FloatConst {
        &self.floats[lit.0 as usize]
    }

    /// The bytes of a [`Tok::Str`], escapes read.
    pub fn str(&self, lit: Lit) -> &Arc<[u8]> {
        &self.strs[lit.0 as usize]
    }

    /// The text of a [`Tok::Note`], without the at-sign.
    pub fn note(&self, lit: Lit) -> &Arc<str> {
        &self.notes[lit.0 as usize]
    }

    /// Whether token `a` of this table and token `b` of `other` spell the same thing.
    pub fn same_across(&self, a: Tok, other: &Self, b: Tok) -> bool {
        match (a, b) {
            (Tok::Int(a), Tok::Int(b)) => self.int(a) == other.int(b),
            (Tok::Float(a), Tok::Float(b)) => self.float(a) == other.float(b),
            (Tok::Str(a), Tok::Str(b)) => self.str(a) == other.str(b),
            (Tok::Note(a), Tok::Note(b)) => self.note(a) == other.note(b),
            _ => a == b && !matches!(a, Tok::Int(_) | Tok::Float(_) | Tok::Str(_) | Tok::Note(_)),
        }
    }

    /// Whether tokens `a` and `b` of this table spell the same thing: literals are equal when
    /// their values are (`==` on `Tok` compares which value each holds, which differs between
    /// two `1`s).
    pub fn same(&self, a: Tok, b: Tok) -> bool {
        match (a, b) {
            (Tok::Int(a), Tok::Int(b)) => self.int(a) == self.int(b),
            (Tok::Float(a), Tok::Float(b)) => self.float(a) == self.float(b),
            (Tok::Str(a), Tok::Str(b)) => self.str(a) == self.str(b),
            (Tok::Note(a), Tok::Note(b)) => self.note(a) == self.note(b),
            _ => a == b && !matches!(a, Tok::Int(_) | Tok::Float(_) | Tok::Str(_) | Tok::Note(_)),
        }
    }
}

/// The tokens of a lexing and the [`Literals`] their `Int`, `Float`, `Str` and `Note` kinds point
/// into. It reads as the slice of tokens.
#[derive(Clone, Debug, Default)]
pub struct TokenList {
    tokens: Vec<Token>,
    literals: Literals,
}

impl TokenList {
    /// `tokens`, whose literal kinds index `literals`.
    pub fn from_parts(tokens: Vec<Token>, literals: Literals) -> Self {
        Self {
            tokens,
            literals,
        }
    }

    /// The tokens and the values they index.
    pub fn into_parts(self) -> (Vec<Token>, Literals) {
        (self.tokens, self.literals)
    }

    /// The values of the literal tokens.
    pub fn literals(&self) -> &Literals {
        &self.literals
    }
}

/// The tokens can be changed in place (their spans, say); a literal kind must keep pointing at
/// the same list's values.
impl std::ops::DerefMut for TokenList {
    fn deref_mut(&mut self) -> &mut [Token] {
        &mut self.tokens
    }
}

impl std::ops::Deref for TokenList {
    type Target = [Token];

    fn deref(&self) -> &[Token] {
        &self.tokens
    }
}

impl IntoIterator for TokenList {
    type IntoIter = std::vec::IntoIter<Token>;
    type Item = Token;

    fn into_iter(self) -> Self::IntoIter {
        self.tokens.into_iter()
    }
}

impl<'a> IntoIterator for &'a TokenList {
    type IntoIter = std::slice::Iter<'a, Token>;
    type Item = &'a Token;

    fn into_iter(self) -> Self::IntoIter {
        self.tokens.iter()
    }
}

/// Makes the lexer read every `#if` condition from its tokens (`true`) or from its text first
/// (`false`, as it is), on this thread.
#[cfg(test)]
pub(crate) fn set_raw_if_off(off: bool) {
    platform_tests::RAW_IF_OFF.with(|flag| flag.set(off));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::FileId;

    /// A token's kind with its value read from the literal table.
    #[derive(Debug, PartialEq)]
    enum Val {
        Ident(Sym),
        Directive(Sym),
        Note(String),
        Int(Int128),
        Float(f64),
        Str(Vec<u8>),
        Punct(P),
        Eof,
    }

    fn kinds(s: &str) -> Vec<Val> {
        let tokens = lex(FileId(0), s).unwrap();
        let lits = tokens.literals();

        tokens
            .iter()
            .map(|t| match t.tok {
                Tok::Ident(s) => Val::Ident(s),
                Tok::Directive(s) => Val::Directive(s),
                Tok::Note(l) => Val::Note(lits.note(l).to_string()),
                Tok::Int(l) => Val::Int(lits.int(l)),
                Tok::Float(l) => Val::Float(lits.float(l).value()),
                Tok::Str(l) => Val::Str(lits.str(l).to_vec()),
                Tok::Punct(p) => Val::Punct(p),
                Tok::Constant(_) | Tok::LayoutCheck => unreachable!("only a lazy lexing makes one"),
                Tok::Eof => Val::Eof,
            })
            .collect()
    }

    /// A token is pushed once per source token, so its size is most of the lexer's memory traffic:
    /// a kind with a four-byte payload, and the span and line flag.
    #[test]
    fn a_token_is_small() {
        assert_eq!(std::mem::size_of::<Tok>(), 8);
        assert_eq!(std::mem::size_of::<Lit>(), 4);
        assert_eq!(std::mem::size_of::<Token>(), 24);
        assert_eq!(std::mem::size_of::<Option<Tok>>(), 8);
    }

    #[test]
    fn basics() {
        let t = kinds("x := 1..2; y :: 0x_ff; z := 1.5e3; #run foo(); @note");

        assert_eq!(t[0], Val::Ident(Sym::intern("x")));
        assert_eq!(t[1], Val::Punct(P::ColonEq));
        assert_eq!(t[2], Val::Int(Int128::new(1)));
        assert_eq!(t[3], Val::Punct(P::DotDot));
        assert_eq!(t[8], Val::Int(Int128::new(255)));
        assert_eq!(t[12], Val::Float(1500.0));
        assert_eq!(t[14], Val::Directive(Sym::intern("run")));
        assert!(matches!(&t[19], Val::Note(n) if n.as_str() == "note"));
    }

    #[test]
    fn decimal_literals_drop_separators() {
        for (text, tok) in [
            ("1_000_000", Val::Int(Int128::new(1_000_000))),
            (
                "340282366920938463463374607431768211455",
                Val::Int(Int128::new(u128::MAX)),
            ),
            ("1_0.2_5", Val::Float(10.25)),
            ("2.5E-2", Val::Float(0.025)),
            ("1_5e+1_0", Val::Float(15e10)),
            ("3.", Val::Float(3.0)),
        ] {
            assert_eq!(kinds(text)[0], tok, "{text}");
        }
    }

    /// Up to 19 plain digits are read as a `u64`; longer ones, and ones with separators, take
    /// the wider path. Both give the number written.
    #[test]
    fn plain_decimal_literals_across_the_fast_path_width() {
        for (text, value) in [
            ("0", 0),
            ("007", 7),
            ("9999999999999999999", 9_999_999_999_999_999_999),
            ("10000000000000000000", 10_000_000_000_000_000_000),
            ("18446744073709551615", u128::from(u64::MAX)),
            ("18446744073709551616", u128::from(u64::MAX) + 1),
            ("0000000000000000000012", 12),
            ("1_0000000000000000000", 10_000_000_000_000_000_000),
        ] {
            assert_eq!(kinds(text)[0], Val::Int(Int128::new(value)), "{text}");
        }

        assert!(lex(FileId(0), "340282366920938463463374607431768211456").is_err());
    }

    #[test]
    fn hex_float_precision_follows_the_bit_pattern_width() {
        for (text, precision) in [
            ("0h3c00", FloatLiteralPrecision::Float32),
            ("0h3f800000", FloatLiteralPrecision::Float32),
            ("0h3f80_0000", FloatLiteralPrecision::Float32),
            ("0h3ff0000000000000", FloatLiteralPrecision::Float64),
            (
                "0h3ff00000000000000000000000000000",
                FloatLiteralPrecision::Float64,
            ),
            ("0H3FF0_0000_0000_0000", FloatLiteralPrecision::Float64),
        ] {
            assert_eq!(float_literal_precision(text, 1.0), precision, "{text}");
        }
    }

    #[test]
    fn decimal_floats_take_either_type_until_float32_has_too_few_digits() {
        for (text, value, precision) in [
            ("1.5", 1.5, FloatLiteralPrecision::Either),
            ("1.1234567", 1.123_456_7, FloatLiteralPrecision::Either),
            ("1.12345678", 1.123_456_78, FloatLiteralPrecision::Either),
            ("1.123456780", 1.123_456_78, FloatLiteralPrecision::Either),
            ("0.123456789", 0.123_456_789, FloatLiteralPrecision::Float64),
            (
                "12342345234.0",
                12_342_345_234.0,
                FloatLiteralPrecision::Either,
            ),
            ("1.0e39", 1.0e39, FloatLiteralPrecision::Float64),
        ] {
            assert_eq!(float_literal_precision(text, value), precision, "{text}");
        }
    }

    #[test]
    fn identifier_separators() {
        let t = kinds("to\\ _pt := f(a.to\\, b);");

        assert_eq!(t[0], Val::Ident(Sym::intern("to_pt")));
        assert_eq!(t[6], Val::Ident(Sym::intern("to")));
        assert_eq!(t[7], Val::Punct(P::Comma));
    }

    #[test]
    fn a_note_runs_to_whitespace() {
        let t = kinds("@short=j @range(1,64) @tag; x");

        assert!(matches!(&t[0], Val::Note(n) if n.as_str() == "short=j"));
        assert!(matches!(&t[1], Val::Note(n) if n.as_str() == "range(1,64)"));
        assert!(matches!(&t[2], Val::Note(n) if n.as_str() == "tag;"));
        assert_eq!(t[3], Val::Ident(Sym::intern("x")));
    }

    #[test]
    fn ordinary_notes_keep_their_text() {
        let t = kinds("@Sill:NoStorage @a.b @k=\"v\" @x:y=1.5 @$Null @v1 @opts(must_exist=false)");
        let text: Vec<&str> = t
            .iter()
            .filter_map(|t| match t {
                Val::Note(n) => Some(n.as_str()),
                _ => None,
            })
            .collect();

        assert_eq!(
            text,
            [
                "Sill:NoStorage",
                "a.b",
                "k=\"v\"",
                "x:y=1.5",
                "$Null",
                "v1",
                "opts(must_exist=false)"
            ]
        );
    }

    #[test]
    fn a_note_stops_at_an_unmatched_closing_bracket() {
        let t = kinds("f :: ($T: Type, $x := true @hidden) -> *T");

        let at = t
            .iter()
            .position(|t| matches!(t, Val::Note(n) if n.as_str() == "hidden"))
            .unwrap();

        assert_eq!(t[at + 1], Val::Punct(P::RParen));
        assert_eq!(t[at + 2], Val::Punct(P::Arrow));

        let t = kinds("@a) @b] @c}");

        assert!(matches!(&t[0], Val::Note(n) if n.as_str() == "a"));
        assert_eq!(t[1], Val::Punct(P::RParen));
        assert!(matches!(&t[2], Val::Note(n) if n.as_str() == "b"));
        assert_eq!(t[3], Val::Punct(P::RBracket));
        assert!(matches!(&t[4], Val::Note(n) if n.as_str() == "c"));
        assert_eq!(t[5], Val::Punct(P::RBrace));
    }

    #[test]
    fn a_comma_or_semicolon_belongs_to_the_note() {
        let t = kinds("@Slider,0,1,1 @TEXCOORD; @note,(hello world) @a , @b ;");

        assert!(matches!(&t[0], Val::Note(n) if n.as_str() == "Slider,0,1,1"));
        assert!(matches!(&t[1], Val::Note(n) if n.as_str() == "TEXCOORD;"));
        assert!(matches!(&t[2], Val::Note(n) if n.as_str() == "note,(hello world)"));
        assert!(matches!(&t[3], Val::Note(n) if n.as_str() == "a"));
        assert_eq!(t[4], Val::Punct(P::Comma));
        assert!(matches!(&t[5], Val::Note(n) if n.as_str() == "b"));
        assert_eq!(t[6], Val::Punct(P::Semi));
    }

    #[test]
    fn a_closer_ends_the_groups_opened_inside_its_own() {
        let t = kinds("@should_fail(.{x=20,) x");

        assert!(matches!(&t[0], Val::Note(n) if n.as_str() == "should_fail(.{x=20,)"));
        assert_eq!(t[1], Val::Ident(Sym::intern("x")));
    }

    #[test]
    fn a_bracketed_note_group_holds_spaces_and_nests() {
        let t = kinds("@note(hello world) @a([x] {y}) @b[1, 2]{3 4} x");

        assert!(matches!(&t[0], Val::Note(n) if n.as_str() == "note(hello world)"));
        assert!(matches!(&t[1], Val::Note(n) if n.as_str() == "a([x] {y})"));
        assert!(matches!(&t[2], Val::Note(n) if n.as_str() == "b[1, 2]{3 4}"));
        assert_eq!(t[3], Val::Ident(Sym::intern("x")));
    }

    #[test]
    fn a_call_style_note_reads_to_its_closing_parenthesis() {
        let t = kinds("@skip_on(.MACOS, reason = \"a ) b\") @a((b c)d) x");

        assert!(
            matches!(&t[0], Val::Note(n) if n.as_str() == "skip_on(.MACOS, reason = \"a ) b\")")
        );
        assert!(matches!(&t[1], Val::Note(n) if n.as_str() == "a((b c)d)"));
        assert_eq!(t[2], Val::Ident(Sym::intern("x")));
    }

    #[test]
    fn a_note_parenthesis_must_close_on_its_line() {
        for text in ["@note(", "@note(a b\nc)", "@note(\"a)", "@a(", "@a{ b"] {
            let error = lex(FileId(0), text).unwrap_err();

            assert_eq!(
                error.code,
                crate::diagnostics::Code::LexUnterminatedNote,
                "{text:?}"
            );
        }
    }

    #[test]
    fn a_backslash_in_a_quoted_part_of_a_note_keeps_the_next_byte() {
        for text in [
            r#"J(r="q\"c")"#,
            r#"J(r="q\"c d")"#,
            r#"J(r="a\\")"#,
            r#"J(r="a\\", s="(")"#,
            r#"J(r="\") ] }", n(1)) "#,
            r#"J(r="( \" [", s)"#,
            r#"k="a\"b""#,
            r"path=a\b",
            r#"a\"b""#,
        ] {
            let source = format!("@{text} x");
            let t = kinds(&source);

            assert!(
                matches!(&t[0], Val::Note(n) if n.as_str() == text.trim_end()),
                "{text:?}: {:?}",
                t[0]
            );
            assert_eq!(t[1], Val::Ident(Sym::intern("x")), "{text:?}");
        }

        // The form with the whole note quoted resolves its escapes, as a string does.
        let t = kinds(r#"@"J(r=\"a)b\")" x"#);

        assert!(matches!(&t[0], Val::Note(n) if n.as_str() == r#"J(r="a)b")"#));
    }

    #[test]
    fn a_quote_in_a_note_that_is_never_closed_is_an_error() {
        for text in [r#"@k="a"#, r#"@k="a\""#, r#"@J(r="a\")"#, r#"@J(r="a\\\")"#] {
            let error = lex(FileId(0), text).unwrap_err();

            assert_eq!(
                error.code,
                crate::diagnostics::Code::LexUnterminatedNote,
                "{text:?}"
            );
        }
    }

    #[test]
    fn leading_dot_floats() {
        let t = kinds("x := .5; y := a.b; z := 1..2;");

        assert_eq!(t[2], Val::Float(0.5));
        assert_eq!(t[7], Val::Punct(P::Dot));
        assert_eq!(t[13], Val::Punct(P::DotDot));
    }

    #[test]
    fn here_strings() {
        let t = kinds("s :: #string END\nhello\n  world\nEND;");

        assert_eq!(t[2], Val::Str(b"hello\n  world\n".to_vec()));
        assert_eq!(t[3], Val::Punct(P::Semi));
        let t = kinds("s :: #string,cr END\r\na\r\nb\n  END");

        assert_eq!(t[2], Val::Str(b"a\r\nb\r\n".to_vec()));
    }

    #[test]
    fn a_quoted_string_holds_newlines_in_a_crlf_file() {
        let t = kinds("s :: \"a\r\nb\r\n\\\r\nc\\r\\n\r\";");

        assert_eq!(t[2], Val::Str(b"a\nb\nc\r\n\r".to_vec()));

        // A CRLF split between two chunks of the scan is still one `\n`.
        for padding in scan::SCAN_CHUNK - 3..scan::SCAN_CHUNK + 3 {
            let text = "x".repeat(padding);
            let t = kinds(&format!("s :: \"{text}\r\n\";"));

            assert_eq!(
                t[2],
                Val::Str(format!("{text}\n").into_bytes()),
                "{padding}"
            );
        }
    }

    #[test]
    fn here_string_names_may_follow_blank_lines_and_comments() {
        for src in [
            "s :: #string\n        END\nbody\nEND;",
            "s :: #string\n\n\tEND\nbody\nEND;",
            "s :: #string // note\n    // more\n    END\nbody\nEND;",
            "s :: #string /* a /* nested */ b */\n END\nbody\nEND;",
            "s :: #string,cr\n END\nbody\nEND;",
        ] {
            let t = kinds(src);
            let body: &[u8] = if src.contains(",cr") {
                b"body\r\n"
            } else {
                b"body\n"
            };

            assert_eq!(t[2], Val::Str(body.to_vec()), "{src:?}");
            assert_eq!(t[3], Val::Punct(P::Semi), "{src:?}");
        }
    }

    #[test]
    fn here_string_names_end_their_line() {
        for src in [
            "s :: #string END junk\nbody\nEND;",
            "s :: #string END // note\nbody\nEND;",
            "s :: #string\n    END junk\nbody\nEND;",
        ] {
            let e = lex(FileId(0), src).unwrap_err();

            assert_eq!(
                e.code,
                crate::diagnostics::Code::LexTextAfterStringTerminator,
                "{src:?}"
            );
        }

        // Whitespace after the name is fine.
        assert_eq!(
            kinds("s :: #string END \t\nx\nEND;")[2],
            Val::Str(b"x\n".as_slice().into())
        );
    }

    #[test]
    fn here_string_flags_cut_off_by_the_end_of_file() {
        // Found by the `lexer` fuzz target: a trailing `\` flag stepped past the end.
        for src in ["#string,\t\t\\", "#string,\\", "#string, \\%"] {
            let e = lex(FileId(0), src).unwrap_err();

            assert!(e.message.contains("here-string"), "{src:?}: {}", e.message);
        }
    }

    #[test]
    fn trivia_reports_comments_but_not_slashes_in_strings() {
        let text = "a // one\n\"http://x\" /* b /* c */ d */ e";
        let (tokens, comments, errors) = lex_with_trivia(FileId(0), text);

        assert!(errors.is_empty());
        assert_eq!(tokens.len(), lex(FileId(0), text).unwrap().len());
        let bodies: Vec<_> = comments.iter().map(|c| (c.kind, c.body(text))).collect();

        assert_eq!(
            bodies,
            [
                (CommentKind::Line, " one"),
                (CommentKind::Block, " b /* c */ d ")
            ]
        );
    }

    #[test]
    fn trivia_keeps_an_unterminated_block_comment() {
        let text = "a /* open\n// x";
        let (tokens, comments, errors) = lex_with_trivia(FileId(0), text);

        assert_eq!(errors.len(), 1);
        assert_eq!(tokens.len(), lex_ide(FileId(0), text).0.len());
        assert_eq!(comments.len(), 1);
        assert!(!comments[0].terminated);
        assert_eq!(comments[0].span.end as usize, text.len());
        assert_eq!(comments[0].body(text), " open\n// x");
    }

    #[test]
    fn nested_comments_and_escapes() {
        let t = kinds("/* a /* b */ c */ \"\\x41\\%\\u00e9\"");

        assert_eq!(t[0], Val::Str(vec![b'A', 0x1f, 0xc3, 0xa9]));
    }

    #[test]
    fn a_decimal_escape_holds_one_byte() {
        assert_eq!(kinds("\"\\d000\\d255\"")[0], Val::Str(vec![0, 255]));

        for src in ["\"\\d256\"", "\"a\\d999\""] {
            let e = lex(FileId(0), src).unwrap_err();

            assert_eq!(
                e.code,
                crate::diagnostics::Code::LexExpectedThreeDecimal,
                "{src}"
            );
            assert_eq!(
                &src[e.span.start as usize..e.span.end as usize],
                &src[src.len() - 6..src.len() - 1]
            );
        }
    }

    #[test]
    fn unknown_escape_of_a_multibyte_character() {
        // Found by the `check` fuzz target: the error span ended inside the escaped character
        // (here U+FFFD, which invalid UTF-8 in a file turns into), and rendering it panicked.
        for src in ["x := \"\\\u{fffd}\";", "x := \"\\é", "\"\\\u{1d11e}"] {
            let e = lex(FileId(0), src).unwrap_err();
            let (start, end) = (e.span.start as usize, e.span.end as usize);

            assert!(src.is_char_boundary(end), "{src:?}: {start}..{end}");
            let escape = &src[start..end];

            assert!(
                escape.starts_with('\\') && escape.chars().count() == 2,
                "{escape:?}"
            );
            assert_eq!(e.message, format!("unknown escape sequence '{escape}'"));
        }
    }

    /// Lex `text` with a stop hook that says yes on its first question; how often it was asked.
    fn asked_before_stopping(text: &str) -> (bool, u32) {
        let mut asked = 0;
        let lexed = lex_stoppable(FileId(0), text, &mut || {
            asked += 1;
            true
        });

        (lexed.is_ok_and(|tokens| tokens.is_none()), asked)
    }

    #[test]
    fn a_huge_block_comment_can_be_stopped() {
        let size = 8 << 20;
        let plain = format!("/*{}*/ x := 1;", " ".repeat(size));
        let nested = format!("/*{}*/ x := 1;", "/* a */ ".repeat(size / 8));
        let lines = format!("/*{}*/ x := 1;", "a\n".repeat(size / 2));

        for text in [plain, nested, lines] {
            assert_eq!(asked_before_stopping(&text), (true, 1));
        }
    }

    #[test]
    fn a_huge_string_literal_can_be_stopped() {
        let size = 8 << 20;
        let plain = format!("x := \"{}\";", "a".repeat(size));
        let escaped = format!("x := \"{}\";", "\\n".repeat(size / 2));

        for text in [plain, escaped] {
            assert_eq!(asked_before_stopping(&text), (true, 1));
        }
    }

    #[test]
    fn a_huge_here_string_can_be_stopped() {
        let text = format!("x := #string END\n{}END;", "line of text\n".repeat(1 << 20));

        assert_eq!(asked_before_stopping(&text), (true, 1));
    }

    #[test]
    fn long_scans_that_are_not_stopped_still_lex_in_full() {
        let text = format!(
            "/*{}*/ x := \"{}\"; y := #string END\n{}END;",
            "/* a */ ".repeat(1 << 20),
            "a".repeat(1 << 22),
            "line\n".repeat(1 << 20),
        );
        let lexed = lex_stoppable(FileId(0), &text, &mut || false);

        assert!(lexed.is_ok_and(|tokens| tokens.is_some_and(|t| t.len() > 8)));
    }

    #[test]
    fn opaque_bytes_are_the_lexical_regions() {
        let text = "// a\nx := \"s\" + f(/* b */ 1);\ny :: #string END\nbody\nEND\n/* c /* d */ */";
        let lexed = Lexed::new(FileId(0), text);
        let regions = lexical_regions(FileId(0), text).unwrap();

        for byte in 0..=text.len() as u32 {
            let inside = regions.iter().any(|s| s.start <= byte && byte < s.end);

            assert_eq!(lexed.opaque_at(byte), inside, "at {byte}");
        }
    }
}
