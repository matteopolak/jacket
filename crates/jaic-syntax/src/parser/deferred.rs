//! Procedure bodies and constant values parsed on first use.
//!
//! `parse_file_for_target` reads the standard library, which is tested to parse on every
//! platform, and most of whose declarations a program never uses. It steps over each procedure
//! body from its `{` to the matching `}` in the token list, and over the value of each constant
//! and variable declared at file level (`name :: value;`, `name: Type = value;`), and keeps
//! where they are in the text. The body or value is lexed again and parsed the first time anything asks for it
//! ([`crate::ast::ProcLit::body`], [`crate::ast::DeclValue::get`]), with the parser state the
//! file's parse had there, so the tree is the one a full parse builds (apart from `AstId`s,
//! which are numbered in creation order). Keeping the text rather than the file's tokens costs
//! a body nothing asks for no memory: the tokens took ten times the text.
use std::ops::Range;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};

use super::scratch::Scratch;
use super::stmt::stmt;
use super::{PResult, Parser, PlatformTarget};
use crate::ast::{
    Arg, AssertCond, AssertStmt, AstId, BinOp, Block, CallHint, CheckBits, Decl, DeclKind,
    DeclValue, Expr, ExprKind, Ident, Int128, Notes, Parens, ParsedLeniency, Spelling, Stmt,
    StmtKind,
};
use crate::diagnostics::Diagnostic;
use crate::few::Few;
use crate::intern::Sym;
use crate::lexer::{LazyLexer, Lit, Literals, P, Tok, Token, ValueRules};
use crate::source::{FileId, Span};

/// The text of a file whose bodies and values are parsed on first use, shared by them.
pub(crate) struct BodySource {
    text: Arc<str>,
    /// The file the parsed spans name: the one the tokens were lexed in, until `move_to` moves
    /// the file.
    file: AtomicU32,
    platform: Option<PlatformTarget>,
}

impl BodySource {
    pub(crate) fn new(text: Arc<str>, file: FileId, platform: Option<PlatformTarget>) -> Self {
        Self {
            text,
            file: AtomicU32::new(file.0),
            platform,
        }
    }

    /// The file the parsed spans name.
    pub(super) fn file(&self) -> u32 {
        self.file.load(Ordering::Relaxed)
    }
}

/// The parser state a deferred parse starts from: what the file's parse had at the first
/// token (with the file's target, which `BodySource` keeps). Each is at most `MAX_NESTING`.
#[derive(Clone, Copy)]
struct ParseContext {
    depth: u16,
    static_if_depth: u16,
    file_level_depth: u16,
}

impl ParseContext {
    /// The state of `parser`, when each part is small enough to keep.
    fn of(parser: &Parser<'_>) -> Option<Self> {
        Some(Self {
            depth: u16::try_from(parser.depth).ok()?,
            static_if_depth: u16::try_from(parser.static_if_depth).ok()?,
            file_level_depth: u16::try_from(parser.file_level_depth).ok()?,
        })
    }
}

/// Tokens of a file stepped over while it was parsed.
#[derive(Clone)]
struct DeferredRange {
    source: Arc<BodySource>,
    /// Byte offsets of the start of the first token and the end of the last.
    start: u32,
    end: u32,
    /// The first token's `newline_before`.
    newline: bool,
    context: ParseContext,
}

impl DeferredRange {
    /// The text from byte `start` to `end`, whose first token follows a line break when `newline`,
    /// when `parser`'s parse defers.
    fn of_text(parser: &Parser<'_>, start: usize, end: usize, newline: bool) -> Option<Self> {
        Some(Self {
            source: parser.deferred.clone()?,
            start: u32::try_from(start).ok()?,
            end: u32::try_from(end).ok()?,
            newline,
            context: ParseContext::of(parser)?,
        })
    }

    /// Tokens `first` to `last` of the parse `parser`, when that parse defers.
    fn new(parser: &Parser<'_>, first: usize, last: usize) -> Option<Self> {
        Some(Self {
            source: parser.deferred.clone()?,
            start: parser.toks[first].span.start,
            end: parser.toks[last].span.end,
            newline: parser.toks[first].newline_before,
            context: ParseContext::of(parser)?,
        })
    }

    /// The file the parsed spans name.
    fn file(&self) -> FileId {
        FileId(self.source.file.load(Ordering::Relaxed))
    }

    /// Whether the tokens of `self` and `other` read the same: the same text (the same allocation,
    /// not equal contents), place, parser state and target. A parse is a function of these.
    fn reads_as(&self, other: &Self) -> bool {
        let (a, b) = (self.context, other.context);

        self.start == other.start
            && self.end == other.end
            && self.newline == other.newline
            && (a.depth, a.static_if_depth, a.file_level_depth)
                == (b.depth, b.static_if_depth, b.file_level_depth)
            && Arc::ptr_eq(&self.source.text, &other.source.text)
            && self.source.platform == other.source.platform
    }

    /// Make the parsed spans of everything deferred in the file name `file`.
    fn move_to(&self, file: FileId) {
        self.source.file.store(file.0, Ordering::Relaxed);
    }

    /// From the first token to the last, in the file the parsed spans name.
    fn span(&self) -> Span {
        Span {
            file: self.file(),
            start: self.start,
            end: self.end,
        }
    }

    /// Runs `parse` over the tokens, lexed again, with the parser state the file's parse had at
    /// the first. It must read them all; `end` names what it should have reached otherwise.
    /// Also returns the constructs read leniently.
    fn parse<'s, T>(
        &'s self,
        end: &str,
        defer_inner: bool,
        parse: impl FnOnce(&mut Parser<'s>) -> PResult<T>,
    ) -> (PResult<T>, Vec<ParsedLeniency>) {
        Scratch::with(|scratch| self.parse_with(scratch, end, defer_inner, parse))
    }

    fn parse_with<'s, T>(
        &'s self,
        scratch: &mut Scratch,
        end: &str,
        defer_inner: bool,
        parse: impl FnOnce(&mut Parser<'s>) -> PResult<T>,
    ) -> (PResult<T>, Vec<ParsedLeniency>) {
        let toks = std::mem::take(&mut scratch.toks);
        let range = self.start as usize..self.end as usize;
        // A procedure is lexed as it is parsed, so that its body can be stepped over in the text.
        let mut parser = match self.source.platform {
            Some(target) if defer_inner => {
                let text = &self.source.text[..range.end];
                let mut feed = LazyLexer::within(self.file(), text, range, target);
                let mut parser = Parser::with_tokens(text, toks, Literals::default());

                feed.set_newline(self.newline);
                parser.feed = Some(Box::new(feed));
                parser
            }
            _ => {
                match crate::lexer::lex_within(
                    self.file(),
                    &self.source.text,
                    range,
                    self.newline,
                    toks,
                ) {
                    Ok(toks) => Parser::new(&self.source.text, toks),
                    Err(error) => return (Err(error), Vec::new()),
                }
            }
        };

        parser.lists = std::mem::take(&mut scratch.lists);
        parser.depth = self.context.depth.into();
        parser.static_if_depth = self.context.static_if_depth.into();
        parser.file_level_depth = self.context.file_level_depth.into();
        parser.platform = self.source.platform;

        if defer_inner {
            parser.deferred = Some(self.source.clone());
        }

        parser.fill_ahead();

        let parsed = parse(&mut parser);
        let parsed = match parser.finish_lexing() {
            Some(error) => {
                parser.lenient = Vec::new();
                Err(error)
            }
            None => parsed.and_then(|parsed| {
                if parser.at_eof() {
                    Ok(parsed)
                } else {
                    Err(parser.expected(end, ""))
                }
            }),
        };

        scratch.toks = parser.toks;
        scratch.lists = parser.lists;
        (parsed, parser.lenient)
    }
}

/// A procedure body stepped over while its file was parsed.
#[derive(Clone)]
pub(crate) struct DeferredBody {
    /// From `{` to the matching `}`.
    range: DeferredRange,
    parsed: OnceLock<ParsedBody>,
}

/// A deferred body once parsed, with what its parse found.
#[derive(Clone)]
pub(crate) struct ParsedBody {
    /// Empty when the parse failed.
    pub(crate) block: Block,
    pub(crate) error: Option<Box<Diagnostic>>,
    pub(crate) lenient: Vec<ParsedLeniency>,
}

impl DeferredBody {
    /// From `{` to `}`, in the file the body's spans name.
    pub(crate) fn span(&self) -> Span {
        self.range.span()
    }

    /// Whether `self` and `other` read the same without parsing either (see `DeferredRange::reads_as`).
    pub(crate) fn reads_as(&self, other: &Self) -> bool {
        self.range.reads_as(&other.range)
    }

    /// Where the body is and the state it is read in, as [`DeferredValue::parts`] does.
    pub(crate) fn parts(&self) -> (u32, u32, bool, [u16; 3]) {
        let c = self.range.context;

        (
            self.range.start,
            self.range.end,
            self.range.newline,
            [c.depth, c.static_if_depth, c.file_level_depth],
        )
    }

    pub(crate) fn is_parsed(&self) -> bool {
        self.parsed.get().is_some()
    }

    pub(crate) fn parsed(&self) -> &ParsedBody {
        self.parsed
            .get_or_init(|| crate::placement::long_lived(|| self.parse()))
    }

    pub(crate) fn parsed_mut(&mut self) -> &mut ParsedBody {
        if self.parsed.get().is_none() {
            let parsed = self.parse();

            let _ = self.parsed.set(parsed);
        }

        match self.parsed.get_mut() {
            Some(parsed) => parsed,
            None => unreachable!("the body was parsed above"),
        }
    }

    /// The file the body's spans will name once parsed.
    pub(crate) fn file(&self) -> FileId {
        self.range.file()
    }

    /// Make the body's spans, and those of everything deferred in its file, name `file` once
    /// parsed.
    pub(crate) fn move_to(&self, file: FileId) {
        self.range.move_to(file);
    }

    fn parse(&self) -> ParsedBody {
        let (block, lenient) =
            self.range
                .parse("the end of the body", false, Parser::parse_proc_body);

        match block {
            Ok(block) => ParsedBody {
                block,
                error: None,
                lenient,
            },
            Err(error) => ParsedBody {
                block: Block {
                    stmts: Vec::new(),
                    span: self.span(),
                    checks_off: CheckBits::NONE,
                },
                error: Some(Box::new(error)),
                lenient,
            },
        }
    }
}

/// The value of a declaration stepped over while its file was parsed.
#[derive(Clone)]
pub(crate) struct DeferredValue {
    /// From the token after the `::`, `:=` or `=` to the last before the `;`.
    range: DeferredRange,
    /// Whether the procedure bodies inside the value are deferred when it is parsed: the value may
    /// be a whole procedure.
    defer_inner: bool,
    /// The kind of the declaration it is the value of.
    kind: DeclKind,
    /// Whether it is the condition of a layout check, which is read without lexing it.
    layout_check: bool,
    /// Whether it is a procedure with a body, which is known before it is parsed.
    procedure: bool,
    /// Boxed, so that a value nothing reads costs a declaration little.
    parsed: OnceLock<Box<ParsedValue>>,
}

/// A deferred value once parsed, with what its parse found.
#[derive(Clone)]
pub(crate) struct ParsedValue {
    /// `None` when the parse failed.
    pub(crate) value: Option<Expr>,
    pub(crate) error: Option<Box<Diagnostic>>,
    pub(crate) lenient: Vec<ParsedLeniency>,
}

impl DeferredValue {
    /// Whether the value is known to be a procedure with a body.
    pub(crate) fn is_procedure(&self) -> bool {
        self.procedure
    }

    /// Whether `self` and `other` read the same without parsing either (see `DeferredRange::reads_as`).
    pub(crate) fn reads_as(&self, other: &Self) -> bool {
        self.defer_inner == other.defer_inner
            && self.kind == other.kind
            && self.range.reads_as(&other.range)
    }

    /// Where the value is, and the parser state it is read in.
    pub(crate) fn parts(&self) -> (u32, u32, bool, [u16; 3]) {
        let c = self.range.context;

        (
            self.range.start,
            self.range.end,
            self.range.newline,
            [c.depth, c.static_if_depth, c.file_level_depth],
        )
    }

    /// The value at `start..end` of `source`, made without reading it.
    pub(super) fn stub(
        source: Arc<BodySource>,
        start: u32,
        end: u32,
        newline: bool,
        context: [u16; 3],
        defer_inner: bool,
    ) -> Self {
        Self {
            range: DeferredRange {
                source,
                start,
                end,
                newline,
                context: ParseContext {
                    depth: context[0],
                    static_if_depth: context[1],
                    file_level_depth: context[2],
                },
            },
            defer_inner,
            kind: DeclKind::Const,
            layout_check: false,
            procedure: false,
            parsed: OnceLock::new(),
        }
    }

    /// The value's tokens, in the file its spans name.
    pub(crate) fn span(&self) -> Span {
        self.range.span()
    }

    /// The text the value is read from.
    pub(crate) fn text(&self) -> &str {
        &self.range.source.text[self.range.start as usize..self.range.end as usize]
    }

    pub(crate) fn is_parsed(&self) -> bool {
        self.parsed.get().is_some()
    }

    pub(crate) fn parsed(&self) -> &ParsedValue {
        self.parsed
            .get_or_init(|| crate::placement::long_lived(|| Box::new(self.parse())))
    }

    pub(crate) fn parsed_mut(&mut self) -> &mut ParsedValue {
        self.parsed();

        match self.parsed.get_mut() {
            Some(parsed) => parsed,
            None => unreachable!("the value was parsed above"),
        }
    }

    /// The file the value's spans will name once parsed.
    pub(crate) fn file(&self) -> FileId {
        self.range.file()
    }

    /// Make the value's spans, and those of everything deferred in its file, name `file` once
    /// parsed.
    pub(crate) fn move_to(&self, file: FileId) {
        self.range.move_to(file);
    }

    fn parse(&self) -> ParsedValue {
        if self.layout_check
            && let Some(value) = self.layout_condition()
        {
            return ParsedValue {
                value: Some(value),
                error: None,
                lenient: Vec::new(),
            };
        }

        let (value, lenient) =
            self.range
                .parse("`;` after the value", self.defer_inner, |parser| {
                    parser.parse_decl_value(self.kind)
                });

        match value {
            Ok(value) => ParsedValue {
                value: Some(value),
                error: None,
                lenient,
            },
            Err(error) => ParsedValue {
                value: None,
                error: Some(Box::new(self.error_with_its_end().unwrap_or(error))),
                lenient,
            },
        }
    }

    /// The tree of a layout check's condition, made from the text. A bindings module has
    /// thousands, and a program that reads typed code has each of its modules' evaluated.
    fn layout_condition(&self) -> Option<Expr> {
        let text = &*self.range.source.text;
        let start = self.range.start as usize;
        let check = crate::lexer::skip::layout_check(text, start - "#assert".len())?;
        let file = self.file();
        let span = |range: Range<usize>| Span {
            file,
            start: range.start as u32,
            end: range.end as u32,
        };
        let name = |range: &Range<usize>| Ident {
            name: Sym::intern(&text[range.clone()]),
            span: span(range.clone()),
        };
        let ident = |range: &Range<usize>| {
            let Ident {
                name,
                span,
            } = name(range);

            Expr::new(ExprKind::Ident(name, crate::ast::AstId::fresh()), span)
        };
        let argument = |value| Arg {
            name: None,
            target: None,
            context: false,
            spread: false,
            value,
        };
        let ty = ident(&check.ty);
        let args = match &check.member {
            Some(member) if check.quoted => vec![
                argument(ty),
                argument(Expr::new(
                    ExprKind::Str(text.as_bytes()[member.clone()].into()),
                    span(member.start - 1..member.end + 1),
                )),
            ],
            Some(member) => vec![argument(Expr::new(
                ExprKind::Member(Box::new(ty), name(member), crate::ast::AstId::fresh()),
                span(check.ty.start..member.end),
            ))],
            None => vec![argument(ty)],
        };
        let call = Expr::new(
            ExprKind::Call {
                callee: Box::new(ident(&check.function)),
                args: args.into(),
                hint: CallHint::None,
                id: crate::ast::AstId::fresh(),
            },
            span(check.function.start..check.call_end),
        );
        let value: u128 = text[check.number.clone()].parse().ok()?;
        let number = Expr::new(
            ExprKind::Int(Int128::new(value), Spelling::Decimal),
            span(check.number.clone()),
        );

        let written = span(check.function.start..check.number.end);

        Some(Expr {
            kind: ExprKind::Binary(BinOp::Eq, Box::new(call), Box::new(number)),
            span: written,
            parens: Some(Parens::new(
                span(start..start + 1),
                span(check.close - 1..check.close),
                written,
            )),
            id: crate::ast::AstId::fresh(),
        })
    }

    /// The error of a value that does not parse as the file's parse words it: that one reads the
    /// `;` after the value too, and may find the mistake there. A procedure may have none.
    fn error_with_its_end(&self) -> Option<Diagnostic> {
        let text = self.range.source.text.as_bytes();
        let last = self.range.end as usize;
        let end =
            crate::lexer::skip::semicolon_end(text, last).or(self.procedure.then_some(last))?;
        let statement = DeferredRange {
            end: u32::try_from(end).ok()?,
            ..self.range.clone()
        };
        let (parsed, _) = statement.parse("the end of the value", self.defer_inner, |parser| {
            parser.parse_decl_value(self.kind)?;
            parser.end_stmt("after statement")
        });

        parsed.err()
    }
}

/// Directives that make a constant's value matter when its file loads: an exported procedure
/// is kept whether or not anything names it, a library may be linked whether or not anything
/// names it, and the value of `name :: #import` is a module.
const READ_AT_LOAD: &[&str] = &["program_export", "library", "system_library", "import"];

/// Directives after which the value's end is not the first one a scan finds: those
/// `parse_decl_suffix` reads, and `#modify`, whose block closes before a struct's body.
const DECL_SUFFIX: &[&str] = &[
    "modify",
    "align",
    "elsewhere",
    "no_reset",
    "deprecated",
    "program_export",
    "type_info_none",
];

/// The values `lexer::statement` leaves to the parser.
pub(super) fn value_rules() -> ValueRules {
    ValueRules {
        reject: READ_AT_LOAD,
        suffix: DECL_SUFFIX,
        refused_names: super::words::flags(),
    }
}

impl Parser<'_> {
    /// At a [`Tok::Constant`]: the declaration it stands for, whose value is parsed on first use.
    pub(super) fn parse_whole_constant(&mut self, constant: Lit) -> PResult<Stmt> {
        let constant = self.lits.constant(constant);
        let span = self.span();
        let value = DeferredRange::of_text(
            self,
            constant.start as usize,
            constant.end as usize,
            constant.newline,
        )
        .map(|range| DeferredValue {
            range,
            defer_inner: constant.procedure,
            kind: DeclKind::Const,
            layout_check: false,
            procedure: constant.procedure,
            parsed: OnceLock::new(),
        })
        .ok_or_else(|| self.expected("a declaration", ""))?;
        let decl = Decl {
            id: AstId::fresh(),
            names: Few::one(Ident {
                name: constant.name,
                span: Span {
                    end: constant.name_end,
                    ..span
                },
            }),
            kind: DeclKind::Const,
            ty: None,
            value: DeclValue::deferred(value),
            using: false,
            as_: false,
            backtick: false,
            notes: Notes::default(),
            span,
            rare: None,
        };

        self.bump();
        Ok(stmt(StmtKind::Decl(Arc::new(decl)), span))
    }

    /// At a [`Tok::LayoutCheck`]: the `#assert` it stands for, whose condition is parsed on first
    /// use.
    pub(super) fn parse_layout_check(&mut self) -> PResult<Stmt> {
        let span = self.span();
        let start = span.start as usize + "#assert".len();
        let cond = DeferredRange::of_text(self, start, span.end as usize, false)
            .map(|range| DeferredValue {
                range,
                defer_inner: false,
                kind: DeclKind::Var,
                layout_check: true,
                procedure: false,
                parsed: OnceLock::new(),
            })
            .ok_or_else(|| self.expected("an `#assert`", ""))?;

        self.bump();
        Ok(stmt(
            StmtKind::Assert(Arc::new(AssertStmt {
                cond: AssertCond::deferred(cond),
                message: None,
                args: Vec::new(),
            })),
            span,
        ))
    }

    /// Whether this parse defers the value of `decl`: it defers, `decl` declares one plain name at
    /// file level, and nothing else reads the value.
    fn may_defer_value(&self, decl: &Decl) -> bool {
        self.deferred.is_some()
            && self.recovery.is_none()
            && !self.in_code_stmt
            && self.depth == self.file_level_depth
            && decl.names.len() == 1
            && !decl.using
            && !decl.as_
            && !decl.backtick
            && decl.rare.is_none()
            && self.pending_operator.is_none()
    }

    /// Whether `decl`, read up to its value, is the plain constant `name :: value;`.
    fn is_plain_constant(decl: &Decl) -> bool {
        decl.kind == DeclKind::Const && decl.ty.is_none()
    }

    /// At the `::` of `decl`, which the lexer stopped after: steps over the value that follows
    /// in the text, without making its tokens, as [`Parser::defer_value`] does with the tokens,
    /// and passes the `::` and the value. `None` leaves everything as it was, for `defer_value`
    /// to look again after the `::` is passed.
    pub(super) fn defer_value_in_text(&mut self, decl: &Decl) -> Option<DeferredValue> {
        if !Self::is_plain_constant(decl)
            || !self.may_defer_value(decl)
            || self.feed.is_none()
            || self.pos + 1 != self.toks.len()
            || !self.at(P::ColonColon)
        {
            return None;
        }

        ParseContext::of(self)?;

        let aggregate = crate::lexer::skip::starts_aggregate(
            self.src.as_bytes(),
            self.toks[self.pos].span.end as usize,
        );
        let feed = self.feed.as_mut()?;
        let end = feed.skip_value(&mut self.toks, aggregate, READ_AT_LOAD, DECL_SUFFIX)?;
        let range = DeferredRange::of_text(self, end.start, end.end, end.newline)?;

        self.paren_closes.take();

        // The `::`, and an aggregate's closing `}`, are the value's own: the parse goes on after.
        self.bump();

        if aggregate {
            self.bump();
        }

        Some(DeferredValue {
            range,
            defer_inner: false,
            kind: decl.kind,
            layout_check: false,
            procedure: false,
            parsed: OnceLock::new(),
        })
    }

    /// At the `{` of a procedure body: step over it to its matching `}` and return it deferred,
    /// when this parse defers bodies and nothing at load time needs this one. A body that
    /// `#import`s is parsed now, since its imports join the module's when the file loads.
    pub(super) fn defer_body(&mut self) -> Option<DeferredBody> {
        self.deferred.as_ref()?;

        if self.recovery.is_some() || self.in_code_stmt {
            return None;
        }

        let open = self.pos;

        // A parse that lexes as it goes steps over the body in the text, making no tokens for
        // it, unless it holds `#import` or does not end where a scan can tell, which the
        // tokens below find.
        if self.feed.is_some() {
            ParseContext::of(self)?;

            let skipped = self
                .feed
                .as_mut()
                .is_some_and(|feed| feed.skip_body(&mut self.toks, open, &["import"]));

            if skipped {
                self.paren_closes.take();

                let body = DeferredBody {
                    range: DeferredRange::new(self, open, open + 1)?,
                    parsed: OnceLock::new(),
                };

                self.pos = open + 2;
                self.fill_ahead();

                return Some(body);
            }
        }

        let mut depth = 0usize;
        let mut close = None;
        let mut at = open;

        while self.reach(at) {
            crate::work::visit(1);

            match &self.toks[at].tok {
                Tok::Punct(P::LBrace | P::DotBrace) => depth += 1,
                Tok::Punct(P::RBrace) => {
                    depth -= 1;

                    if depth == 0 {
                        close = Some(at);
                        break;
                    }
                }
                Tok::Directive(name) if name.as_str() == "import" => return None,
                Tok::Eof => return None,
                _ => {}
            }

            at += 1;
        }

        let close = close?;
        let body = DeferredBody {
            range: DeferredRange::new(self, open, close)?,
            parsed: OnceLock::new(),
        };

        self.pos = close + 1;
        self.fill_ahead();
        Some(body)
    }

    /// After the `::` of `decl`: step over its value and return it deferred, when this parse
    /// defers, `decl` declares one plain name at file level, and nothing reads the value unless
    /// the program uses it. The value ends at the `;` (left for the statement to take) or, for
    /// an `enum`, at the `}` of its body. Any other shape is parsed now: a `struct` or `union`
    /// (every compile lays out each top-level one), a value with a body of its own (a
    /// procedure's is deferred by itself), several values, a here-string, or a token
    /// `parse_decl_suffix` would read.
    pub(super) fn defer_value(&mut self, decl: &Decl) -> Option<DeferredValue> {
        if !Self::is_plain_constant(decl) || !self.may_defer_value(decl) {
            return None;
        }

        let first = self.pos;
        let aggregate = matches!(self.kw(), Some("struct" | "union" | "enum" | "enum_flags"));
        let mut depth = 0usize;
        let mut last = None;

        let mut at = first;

        while self.reach(at) {
            crate::work::visit(1);

            if self.ends_value(&self.toks[at], aggregate, &mut depth)? {
                last = if aggregate {
                    Some(at)
                } else {
                    at.checked_sub(1).filter(|&l| l >= first)
                };

                break;
            }

            at += 1;
        }

        let last = last?;

        // A full parse reads an operator after the body as more of the expression, and a
        // directive on the same line as a declaration flag.
        if aggregate {
            self.reach(last + 1);

            let next = &self.toks[(last + 1).min(self.toks.len() - 1)];
            let ends = match &next.tok {
                Tok::Punct(P::Semi | P::RBrace) | Tok::Eof | Tok::Note(_) => true,
                // A struct's `#modify` may be written after its body.
                Tok::Directive(name) if name.as_str() == "modify" => false,
                Tok::Ident(_) | Tok::Directive(_) | Tok::Constant(_) | Tok::LayoutCheck => {
                    next.newline_before
                }
                _ => false,
            };

            if !ends {
                return None;
            }
        }

        let value = DeferredValue {
            range: DeferredRange::new(self, first, last)?,
            defer_inner: false,
            kind: decl.kind,
            layout_check: false,
            procedure: false,
            parsed: OnceLock::new(),
        };

        self.pos = last + 1;
        self.fill_ahead();
        Some(value)
    }

    /// Whether `token`, `depth` brackets into a value, ends it: the `;` after it, or the `}` that
    /// closes an `aggregate`. `None` when the value is one to parse now (see `defer_value`).
    fn ends_value(&self, token: &Token, aggregate: bool, depth: &mut usize) -> Option<bool> {
        match &token.tok {
            Tok::Punct(P::LParen | P::LBracket | P::DotBracket | P::DotBrace) => *depth += 1,
            Tok::Punct(P::LBrace) if *depth == 0 && !aggregate => return None,
            Tok::Punct(P::LBrace) => *depth += 1,
            Tok::Punct(P::RParen | P::RBracket) => *depth = depth.checked_sub(1)?,
            Tok::Punct(P::RBrace) => {
                *depth = depth.checked_sub(1)?;

                return Some(*depth == 0 && aggregate);
            }
            Tok::Punct(P::Semi) if *depth == 0 => return (!aggregate).then_some(true),
            Tok::Punct(P::Comma) if *depth == 0 => return None,
            Tok::Note(_) if *depth == 0 => return None,
            Tok::Directive(name)
                if READ_AT_LOAD.contains(&name.as_str())
                    || (*depth == 0 && DECL_SUFFIX.contains(&name.as_str())) =>
            {
                return None;
            }
            Tok::Str(_) if self.src.as_bytes().get(token.span.start as usize) == Some(&b'#') => {
                return None;
            }
            Tok::Eof => return None,
            _ => {}
        }

        Some(false)
    }

    /// At the value of `decl`, a variable or a constant with its type written: steps over it and
    /// returns it deferred, when this parse defers, `decl` declares one plain name at file level,
    /// and nothing reads the value unless the program uses it. The tokens made already are
    /// looked at, and what follows them is stepped over in the text: a table of numbers costs
    /// neither tokens nor a tree. A value [`Parser::defer_value`] would parse now is parsed now.
    pub(super) fn defer_initializer(&mut self, decl: &Decl) -> Option<DeferredValue> {
        if Self::is_plain_constant(decl) || !self.may_defer_value(decl) {
            return None;
        }

        let first = self.pos;
        let (start, newline) = (
            self.toks[first].span.start as usize,
            self.toks[first].newline_before,
        );
        let mut depth = 0usize;
        let mut last = None;

        ParseContext::of(self)?;

        for at in first..self.toks.len() {
            crate::work::visit(1);

            if self.ends_value(&self.toks[at], false, &mut depth)? {
                last = Some(at.checked_sub(1).filter(|&l| l >= first)?);
                break;
            }
        }

        let (end, next) = if let Some(last) = last {
            (self.toks[last].span.end as usize, last + 1)
        } else {
            let made = &self.toks[first..];
            let end =
                self.feed
                    .as_mut()?
                    .skip_rest_of_value(made, depth, READ_AT_LOAD, DECL_SUFFIX)?;

            (end, self.toks.len())
        };
        let range = DeferredRange::of_text(self, start, end, newline)?;

        self.paren_closes.take();
        // The `;` is made now when the value ran past the tokens there were.
        self.reach(next);
        self.pos = next;
        self.fill_ahead();

        Some(DeferredValue {
            range,
            defer_inner: false,
            kind: decl.kind,
            layout_check: false,
            procedure: false,
            parsed: OnceLock::new(),
        })
    }
}
