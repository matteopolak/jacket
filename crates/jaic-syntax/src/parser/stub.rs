//! A constant declaration made again without reading it.
//!
//! A compiled unit remembers where each of its plain constant declarations is written and what
//! it looks like around its value (`Name :: value;`, a procedure or a constant the parser steps
//! over). [`stub_stmt`] makes the statement from that alone: the names and spans are the
//! record's, and the value waits to be read from the text the first time something asks for it.
//! [`stub_shape`] says what to remember, and for which statements the stub reads the same as
//! the statement a full parse makes; the caller checks that with [`super::same_shape`].
use std::sync::Arc;

use super::deferred::{BodySource, DeferredValue};
use super::{PlatformTarget, stmt::stmt};
use crate::ast::{AstId, Decl, DeclKind, DeclValue, ExprKind, Ident, Notes, Stmt, StmtKind};
use crate::few::Few;
use crate::intern::Sym;
use crate::source::{FileId, Span};

/// What a stub is made from. Offsets are bytes of the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StubShape {
    pub name: String,
    pub name_start: u32,
    pub name_end: u32,
    /// The statement's span, which the declaration's equals.
    pub start: u32,
    pub end: u32,
    /// From the value's first token to its last.
    pub value_start: u32,
    pub value_end: u32,
    /// Whether a line ends between `::` and the value.
    pub newline: bool,
    /// `depth`, `static_if_depth` and `file_level_depth` the value is read with.
    pub context: [u16; 3],
}

/// The text of a library file whose stubs read their values from it.
#[derive(Clone)]
pub struct StubSource(Arc<BodySource>);

impl StubSource {
    /// The source of `text`, read as the file `file` for `target`.
    #[must_use]
    pub fn new(text: Arc<str>, file: FileId, target: PlatformTarget) -> Self {
        Self(Arc::new(BodySource::new(text, file, Some(target))))
    }
}

/// What `statement` of a file parsed for a target is made from again, if it is a plain constant
/// with one name whose value the parser left for later or is a procedure with a body left for
/// later and no `#program_export`: nothing read when the file loads depends on either.
#[must_use]
pub fn stub_shape(statement: &Stmt, text: &str) -> Option<StubShape> {
    let StmtKind::Decl(decl) = &statement.kind else {
        return None;
    };

    if decl.kind != DeclKind::Const
        || decl.names.len() != 1
        || decl.ty.is_some()
        || decl.using
        || decl.as_
        || decl.backtick
        || !decl.notes.is_empty()
        || !statement.notes.is_empty()
        || decl.rare.is_some()
        || decl.span != statement.span
    {
        return None;
    }

    let name = decl.names[0];

    // The parse of an operator's value knows it is the operator's.
    if name.name.as_str().starts_with("operator") {
        return None;
    }

    let (value_start, value_end, newline, context) = if let Some(parts) = decl.value.pending_parts()
    {
        parts
    } else {
        // A procedure whose header is read now and whose body is not, or a struct or union
        // with no parameters.
        let value = decl.value.get_parsed()?;

        match &value.kind {
            ExprKind::Proc(lit) => {
                if lit.header.flags.program_export.is_some()
                    || !lit.body_pending()
                    || value.parens.is_some()
                {
                    return None;
                }
            }
            ExprKind::Struct(lit) => {
                if !lit.params.is_empty() || value.parens.is_some() {
                    return None;
                }
            }
            _ => return None,
        }

        // The value's first token may come before its expression's span (`inline`, `#no_inline`).
        let (first, newline) = first_token_after_colons(text, name.span.end as usize)?;

        (first as u32, value.span.end, newline, [1, 0, 1])
    };

    Some(StubShape {
        name: name.name.as_str().to_owned(),
        name_start: name.span.start,
        name_end: name.span.end,
        start: statement.span.start,
        end: statement.span.end,
        value_start,
        value_end,
        newline,
        context,
    })
}

/// The statement `shape` stands for, in the file `source` is the text of.
#[must_use]
pub fn stub_stmt(source: &StubSource, shape: &StubShape) -> Stmt {
    let file = FileId(source.0.file());
    let span = Span {
        file,
        start: shape.start,
        end: shape.end,
    };
    let value = DeferredValue::stub(
        source.0.clone(),
        shape.value_start,
        shape.value_end,
        shape.newline,
        shape.context,
        true,
    );
    let decl = Decl {
        id: AstId::fresh(),
        names: Few::one(Ident {
            name: Sym::intern(&shape.name),
            span: Span {
                file,
                start: shape.name_start,
                end: shape.name_end,
            },
        }),
        kind: DeclKind::Const,
        ty: None,
        value: DeclValue::stubbed(value),
        using: false,
        as_: false,
        backtick: false,
        notes: Notes::default(),
        span,
        rare: None,
    };

    stmt(StmtKind::Decl(Arc::new(decl)), span)
}

/// Where the first token after the `::` that follows `from` starts, and whether a line ends on
/// the way. Blanks and comments (block comments nest) are skipped.
fn first_token_after_colons(text: &str, from: usize) -> Option<(usize, bool)> {
    let skip = |mut at: usize, newline: &mut bool| -> Option<usize> {
        let bytes = text.as_bytes();

        loop {
            match bytes.get(at)? {
                b'\n' => {
                    *newline = true;
                    at += 1;
                }
                b' ' | b'\t' | b'\r' => at += 1,
                b'/' if bytes.get(at + 1) == Some(&b'/') => {
                    while *bytes.get(at)? != b'\n' {
                        at += 1;
                    }
                }
                b'/' if bytes.get(at + 1) == Some(&b'*') => {
                    let mut depth = 0;

                    loop {
                        match (bytes.get(at)?, bytes.get(at + 1)) {
                            (b'/', Some(b'*')) => {
                                depth += 1;
                                at += 2;
                            }
                            (b'*', Some(b'/')) => {
                                depth -= 1;
                                at += 2;

                                if depth == 0 {
                                    break;
                                }
                            }
                            (b'\n', _) => {
                                *newline = true;
                                at += 1;
                            }
                            _ => at += 1,
                        }
                    }
                }
                _ => return Some(at),
            }
        }
    };
    let mut ignored = false;
    let colons = skip(from, &mut ignored)?;

    if !text[colons..].starts_with("::") {
        return None;
    }

    let mut newline = false;
    let first = skip(colons + 2, &mut newline)?;

    Some((first, newline))
}
