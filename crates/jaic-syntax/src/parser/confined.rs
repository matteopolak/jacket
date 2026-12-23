//! Recovery that stays inside a range of a text: what an editor needs to know to read one
//! declaration again where the rest of the file was read before.
//!
//! The text is read whole, as [`parse_file_ide`](super::parse_file_ide) reads it, and the read
//! is confined to the range when nothing crosses its edges: no item of the top level, no brace
//! and no lexical error. What the parser makes of the text on either side is then decided by the
//! bytes there, which the caller knows did not change.
use std::ops::Range;

use super::items::Errors;
use super::{Diagnostic, FileId, P, Parser, Tok};
use crate::ast::{ParsedLeniency, Stmt};

/// A read of a text whose recovery from errors stays inside a range.
pub struct Confined {
    /// The statements written in the range.
    pub stmts: Vec<Stmt>,
    /// The constructs of the range that are read although the compiler rejects them.
    pub lenient: Vec<ParsedLeniency>,
    /// The syntax errors in the range.
    pub errors: Vec<Diagnostic>,
    /// The statements written outside the range, in order.
    pub outside: Vec<Stmt>,
    /// The syntax errors outside the range.
    pub outside_errors: Vec<Diagnostic>,
}

/// Whether every `{` of `text[range]` is closed in it and every `}` closes one of them: text
/// put in the place of such a range leaves the braces around it as they were paired.
fn braces_balanced(text: &str, range: Range<usize>) -> bool {
    let Some(inside) = text.get(range) else {
        return false;
    };
    let (tokens, _) = crate::lexer::lex_ide(FileId(0), inside);
    let mut open = 0usize;

    for token in &tokens {
        match token.tok {
            Tok::Punct(P::LBrace | P::DotBrace) => open += 1,
            Tok::Punct(P::RBrace) => match open.checked_sub(1) {
                Some(left) => open = left,
                None => return false,
            },
            _ => {}
        }
    }

    open == 0
}

/// Reads `text`, and when what goes wrong in `range` stays in it, what the range and the rest
/// hold. `None` when the damage leaves the range: a brace of it is not paired within it, a
/// literal is scanned again to the end of the file, or an item of the top level or an error
/// crosses an edge of the range.
///
/// ```
/// # use jaic_syntax::parser::parse_confined;
/// # use jaic_syntax::source::FileId;
/// let text = "a :: 1;\nb :: (;\nc :: 3;\n";
/// let read = parse_confined(FileId(0), text, 8..15).unwrap();
///
/// assert_eq!((read.outside.len(), read.errors.len()), (2, 1));
/// assert!(parse_confined(FileId(0), "a :: 1;\nf :: () {\nc :: 3;\n", 8..17).is_none());
/// ```
pub fn parse_confined(file: FileId, text: &str, range: Range<usize>) -> Option<Confined> {
    if !braces_balanced(text, range.clone()) {
        return None;
    }

    let (tokens, lexical) = crate::lexer::lex_ide(file, text);
    let mut parser = Parser::new(text, tokens);
    let mut errors = Errors::default();
    let mut read = Confined {
        stmts: Vec::new(),
        lenient: Vec::new(),
        errors: Vec::new(),
        outside: Vec::new(),
        outside_errors: Vec::new(),
    };
    let within = |start: usize, end: usize| range.start <= start && end <= range.end;
    let apart = |start: usize, end: usize| end <= range.start || range.end <= start;

    while !parser.at_eof() {
        let item = parser.parse_raw_item(&mut errors);

        if !parser.ide_rescans.is_empty() {
            return None;
        }

        // The `;` that ends a declaration is not part of its span.
        let last = parser.toks[item.first..item.end]
            .iter()
            .rev()
            .find(|t| !matches!(t.tok, Tok::Punct(P::Semi) | Tok::Eof));
        let start = item.base as usize;
        let end = last.map_or(start, |t| t.span.end as usize);

        if within(start, end) {
            read.stmts.extend(item.stmts);
            read.lenient.extend(item.lenient);
        } else if apart(start, end) {
            read.outside.extend(item.stmts);
        } else {
            return None;
        }
    }

    for error in lexical.into_iter().chain(errors.list) {
        let (start, end) = (error.span.start as usize, error.span.end as usize);

        if within(start, end) {
            read.errors.push(error);
        } else if apart(start, end) {
            read.outside_errors.push(error);
        } else {
            return None;
        }
    }

    Some(read)
}
