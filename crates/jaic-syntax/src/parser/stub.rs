//! A declaration made again without reading it.
//!
//! A compiled unit remembers where each of its plain declarations is written and what loading
//! its file reads of it ([`StubKind`]): a constant (`Name :: value;`, a procedure or a constant
//! the parser steps over), a `using` enum with its member names, or a foreign variable.
//! [`stub_stmt`] makes the statement from that alone: the names and spans are the record's, and
//! a value waits to be read from the text the first time something asks for it.
//! [`stub_shape`] says what to remember, and for which statements the stub reads the same as
//! the statement a full parse makes; the caller checks that with [`super::same_shape`].
use std::sync::Arc;

use super::deferred::{BodySource, DeferredValue};
use super::{PlatformTarget, stmt::stmt};
use crate::ast::{
    AstId, Decl, DeclKind, DeclRare, DeclValue, EnumItem, Expr, ExprKind, Foreign, ForeignName,
    Ident, Notes, Stmt, StmtKind, UnOp,
};
use crate::few::Few;
use crate::intern::Sym;
use crate::source::{FileId, Span};

/// What a stub is made from. Offsets are bytes of the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StubShape {
    pub name: StubName,
    /// The statement's span, which the declaration's equals.
    pub start: u32,
    pub end: u32,
    pub kind: StubKind,
}

/// A name and where it is written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StubName {
    pub name: String,
    pub start: u32,
    pub end: u32,
}

/// What the declaration declares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StubKind {
    /// `Name :: value;`
    Constant(StubValue),
    /// `using Name :: enum { .. }`, every item of it a member: loading the file declares each
    /// member's name beside the enum.
    UsingEnum {
        value: StubValue,
        members: Vec<StubName>,
    },
    /// `name: Type #elsewhere library "symbol";`
    Foreign(StubForeign),
}

/// Where a value is, and the state it is read in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StubValue {
    /// From the value's first token to its last.
    pub start: u32,
    pub end: u32,
    /// Whether a line ends between `::` and the value.
    pub newline: bool,
    /// `depth`, `static_if_depth` and `file_level_depth` the value is read with.
    pub context: [u16; 3],
}

/// A foreign variable's type, which is a name or a pointer to one, and where it comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StubForeign {
    /// Where each `*` before the type's name is, outermost first.
    pub stars: Vec<u32>,
    pub ty: StubName,
    /// Where `#elsewhere` is written.
    pub flag_start: u32,
    pub flag_end: u32,
    pub library: Option<StubName>,
    /// The symbol, when it is not the variable's name.
    pub symbol: Option<String>,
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

impl StubName {
    fn of(name: Ident) -> Self {
        Self {
            name: name.name.as_str().to_owned(),
            start: name.span.start,
            end: name.span.end,
        }
    }

    fn ident(&self, file: FileId) -> Ident {
        Ident {
            name: Sym::intern(&self.name),
            span: Span {
                file,
                start: self.start,
                end: self.end,
            },
        }
    }
}

/// What `statement` of a file parsed for a target is made from again, if it is one of
/// [`StubKind`] with one name and nothing else to it (a note, a modifier, a flag): what loading
/// the file reads of the declaration is then in the stub. A constant's value is one the parser
/// left for later, or a procedure with a body left for later and no `#program_export`.
#[must_use]
pub fn stub_shape(statement: &Stmt, text: &str) -> Option<StubShape> {
    let StmtKind::Decl(decl) = &statement.kind else {
        return None;
    };

    if decl.names.len() != 1
        || decl.as_
        || decl.backtick
        || !decl.notes.is_empty()
        || !statement.notes.is_empty()
        || decl.span != statement.span
    {
        return None;
    }

    // The parse of an operator's value knows it is the operator's.
    if decl.names[0].name.as_str().starts_with("operator") {
        return None;
    }

    let kind = match decl.kind {
        DeclKind::Const if decl.ty.is_some() || decl.rare.is_some() => return None,
        DeclKind::Const if decl.using => using_enum(decl, text)?,
        DeclKind::Const => StubKind::Constant(constant_value(decl, text)?),
        DeclKind::Var => StubKind::Foreign(foreign_variable(decl)?),
    };

    Some(StubShape {
        name: StubName::of(decl.names[0]),
        start: statement.span.start,
        end: statement.span.end,
        kind,
    })
}

/// The value of the constant `decl`, if a stub can stand for it.
fn constant_value(decl: &Decl, text: &str) -> Option<StubValue> {
    if let Some((start, end, newline, context)) = decl.value.pending_parts() {
        return Some(StubValue {
            start,
            end,
            newline,
            context,
        });
    }

    // A procedure whose header is read now and whose body is not, or a struct or union with no
    // parameters.
    let value = decl.value.get_parsed()?;

    match &value.kind {
        ExprKind::Proc(lit) => {
            if lit.header.flags.program_export.is_some() || !lit.body_pending() {
                return None;
            }
        }
        ExprKind::Struct(lit) if lit.params.is_empty() => {}
        _ => return None,
    }

    parsed_value(decl, value, text)
}

/// Where `value`, which the parse of the file read, is written after the `::` of `decl`.
fn parsed_value(decl: &Decl, value: &Expr, text: &str) -> Option<StubValue> {
    if value.parens.is_some() {
        return None;
    }

    // The value's first token may come before its expression's span (`inline`, `#no_inline`).
    let (first, newline) = first_token_after_colons(text, decl.names[0].span.end as usize)?;

    Some(StubValue {
        start: first as u32,
        end: value.span.end,
        newline,
        context: [1, 0, 1],
    })
}

/// The stub of `using Name :: enum { .. }`. An enum with an item that is not a member brings
/// names only a check of it knows.
fn using_enum(decl: &Decl, text: &str) -> Option<StubKind> {
    let value = decl.value.get_parsed()?;
    let ExprKind::Enum(lit) = &value.kind else {
        return None;
    };
    let members = lit
        .items
        .iter()
        .map(|item| match item {
            EnumItem::Member(member) => Some(StubName::of(member.name)),
            _ => None,
        })
        .collect::<Option<_>>()?;

    Some(StubKind::UsingEnum {
        value: parsed_value(decl, value, text)?,
        members,
    })
}

/// The stub of `name: Type #elsewhere library "symbol";`.
fn foreign_variable(decl: &Decl) -> Option<StubForeign> {
    if decl.using || decl.value.is_some() {
        return None;
    }

    let rare = decl.rare.as_deref()?;
    let foreign = rare.foreign.as_ref()?;
    let [flag] = rare.flags.as_slice() else {
        return None;
    };
    let mut ty = decl.ty.as_ref()?;
    let mut stars = Vec::new();

    // Anything else `rare` holds makes the declaration read differently from its stub.
    if flag.name.as_str() != "elsewhere" || rare.align.is_some() {
        return None;
    }

    while let ExprKind::Unary(UnOp::Star, inner) = &ty.kind
        && ty.parens.is_none()
    {
        stars.push(ty.span.start);
        ty = inner;
    }

    let ExprKind::Ident(name, _) = ty.kind else {
        return None;
    };

    if ty.parens.is_some() {
        return None;
    }

    Some(StubForeign {
        stars,
        ty: StubName::of(Ident {
            name,
            span: ty.span,
        }),
        flag_start: flag.span.start,
        flag_end: flag.span.end,
        library: foreign.library.map(StubName::of),
        symbol: match &foreign.name {
            ForeignName::Default => None,
            ForeignName::Named(symbol) => Some(symbol.to_string()),
        },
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
    let deferred = |value: &StubValue| {
        DeferredValue::stub(
            source.0.clone(),
            value.start,
            value.end,
            value.newline,
            value.context,
            true,
        )
    };
    let (mut kind, mut ty, mut rare) = (DeclKind::Const, None, None);
    let value = match &shape.kind {
        StubKind::Constant(value) => DeclValue::stubbed(deferred(value)),
        StubKind::UsingEnum {
            value,
            members,
        } => DeclValue::stubbed_enum(
            deferred(value),
            members.iter().map(|m| m.ident(file)).collect(),
        ),
        StubKind::Foreign(foreign) => {
            kind = DeclKind::Var;
            ty = Some(foreign.type_expr(file));
            rare = Some(Box::new(foreign.rare(file)));
            DeclValue::default()
        }
    };
    let decl = Decl {
        id: AstId::fresh(),
        names: Few::one(shape.name.ident(file)),
        kind,
        ty,
        value,
        using: matches!(shape.kind, StubKind::UsingEnum { .. }),
        as_: false,
        backtick: false,
        notes: Notes::default(),
        span,
        rare,
    };

    stmt(StmtKind::Decl(Arc::new(decl)), span)
}

impl StubForeign {
    fn type_expr(&self, file: FileId) -> Expr {
        let name = self.ty.ident(file);
        let mut ty = Expr {
            kind: ExprKind::Ident(name.name, crate::ast::AstId::fresh()),
            span: name.span,
            parens: None,
            id: crate::ast::AstId::fresh(),
        };

        for &start in self.stars.iter().rev() {
            ty = Expr {
                span: Span {
                    start,
                    ..ty.span
                },
                kind: ExprKind::Unary(UnOp::Star, Box::new(ty)),
                parens: None,
                id: crate::ast::AstId::fresh(),
            };
        }

        ty
    }

    fn rare(&self, file: FileId) -> DeclRare {
        DeclRare {
            flags: vec![Ident {
                name: Sym::intern("elsewhere"),
                span: Span {
                    file,
                    start: self.flag_start,
                    end: self.flag_end,
                },
            }],
            foreign: Some(Foreign {
                library: self.library.as_ref().map(|library| library.ident(file)),
                name: match &self.symbol {
                    None => ForeignName::Default,
                    Some(symbol) => ForeignName::Named(symbol.as_str().into()),
                },
            }),
            ..DeclRare::default()
        }
    }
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
