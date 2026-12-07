//! Procedure bodies and constant values parsed on first use.
//!
//! `parse_file_for_target` reads the standard library, which is tested to parse on every
//! platform, and most of whose declarations a program never uses. It steps over each procedure
//! body from its `{` to the matching `}` in the token list, and over the value of each constant
//! declared at file level (`name :: value;`), and keeps the token range. The body or value is
//! parsed from those tokens the first time anything asks for it ([`crate::ast::ProcLit::body`],
//! [`crate::ast::DeclValue::get`]), with the parser state the file's parse had there, so the
//! tree is the one a full parse builds (apart from `AstId`s, which are numbered in creation
//! order).
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};

use super::{PResult, Parser, PlatformTarget};
use crate::ast::{Block, CheckBits, Decl, DeclKind, Expr, ParsedLeniency};
use crate::diagnostics::Diagnostic;
use crate::lexer::{P, Tok, Token};
use crate::source::{FileId, Span};

/// The text and tokens of a file whose bodies and values are parsed on first use, shared by
/// them.
pub(crate) struct BodySource {
    text: Arc<str>,
    /// Every token of the file, set when the file's parse ends.
    tokens: OnceLock<Vec<Token>>,
    /// The file the parsed spans name: the one the tokens were lexed in, until `move_to` moves
    /// the file.
    file: AtomicU32,
    platform: Option<PlatformTarget>,
}

impl BodySource {
    pub(crate) fn new(text: Arc<str>, file: FileId, platform: Option<PlatformTarget>) -> Self {
        Self {
            text,
            tokens: OnceLock::new(),
            file: AtomicU32::new(file.0),
            platform,
        }
    }

    /// Keep the file's tokens, once its parse has ended.
    pub(crate) fn finish(&self, tokens: Vec<Token>) {
        let _ = self.tokens.set(tokens);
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

/// Tokens of a file stepped over while it was parsed.
#[derive(Clone)]
struct DeferredRange {
    source: Arc<BodySource>,
    /// Token indices of the first and the last token.
    first: u32,
    last: u32,
    /// Byte offsets of the start of the first token and the end of the last.
    start: u32,
    end: u32,
    context: ParseContext,
}

impl DeferredRange {
    /// Tokens `first` to `last` of the parse `parser`, when that parse defers.
    fn new(parser: &Parser<'_>, first: usize, last: usize) -> Option<Self> {
        Some(Self {
            source: parser.deferred.clone()?,
            first: u32::try_from(first).ok()?,
            last: u32::try_from(last).ok()?,
            start: parser.toks[first].span.start,
            end: parser.toks[last].span.end,
            context: ParseContext {
                depth: u16::try_from(parser.depth).ok()?,
                static_if_depth: u16::try_from(parser.static_if_depth).ok()?,
                file_level_depth: u16::try_from(parser.file_level_depth).ok()?,
            },
        })
    }

    /// The file the parsed spans name.
    fn file(&self) -> FileId {
        FileId(self.source.file.load(Ordering::Relaxed))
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

    /// Runs `parse` over the tokens, with the parser state the file's parse had at the first.
    /// It must read them all; `end` names what it should have reached otherwise. Also returns
    /// the constructs read leniently.
    fn parse<'s, T>(
        &'s self,
        end: &str,
        parse: impl FnOnce(&mut Parser<'s>) -> PResult<T>,
    ) -> (PResult<T>, Vec<ParsedLeniency>) {
        let Some(tokens) = self.source.tokens.get() else {
            unreachable!("deferred tokens are read only once their file's parse has ended")
        };
        let file = self.file();
        let range = &tokens[self.first as usize..=self.last as usize];
        let mut toks = Vec::with_capacity(range.len() + 1);

        toks.extend(range.iter().map(|token| Token {
            span: Span {
                file,
                ..token.span
            },
            ..token.clone()
        }));
        toks.push(Token {
            tok: Tok::Eof,
            span: Span {
                file,
                start: self.end,
                end: self.end,
            },
            newline_before: false,
        });

        let mut parser = Parser::new(&self.source.text, toks);

        parser.depth = self.context.depth.into();
        parser.static_if_depth = self.context.static_if_depth.into();
        parser.file_level_depth = self.context.file_level_depth.into();
        parser.platform = self.source.platform;

        let parsed = parse(&mut parser).and_then(|parsed| {
            if parser.at_eof() {
                Ok(parsed)
            } else {
                Err(parser.expected(end, ""))
            }
        });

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

    pub(crate) fn is_parsed(&self) -> bool {
        self.parsed.get().is_some()
    }

    pub(crate) fn parsed(&self) -> &ParsedBody {
        self.parsed.get_or_init(|| self.parse())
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
        let (block, lenient) = self
            .range
            .parse("the end of the body", Parser::parse_proc_body);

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

/// The value of a constant stepped over while its file was parsed.
#[derive(Clone)]
pub(crate) struct DeferredValue {
    /// From the token after `::` to the last before the `;`.
    range: DeferredRange,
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
    /// The value's tokens, in the file its spans name.
    pub(crate) fn span(&self) -> Span {
        self.range.span()
    }

    pub(crate) fn is_parsed(&self) -> bool {
        self.parsed.get().is_some()
    }

    pub(crate) fn parsed(&self) -> &ParsedValue {
        self.parsed.get_or_init(|| Box::new(self.parse()))
    }

    pub(crate) fn parsed_mut(&mut self) -> &mut ParsedValue {
        if self.parsed.get().is_none() {
            let parsed = Box::new(self.parse());

            let _ = self.parsed.set(parsed);
        }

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
        let (value, lenient) = self.range.parse("`;` after the value", |parser| {
            parser.parse_decl_value(DeclKind::Const)
        });

        match value {
            Ok(value) => ParsedValue {
                value: Some(value),
                error: None,
                lenient,
            },
            Err(error) => ParsedValue {
                value: None,
                error: Some(Box::new(error)),
                lenient,
            },
        }
    }
}

/// Directives that make a constant's value matter when its file loads: an exported procedure
/// is kept whether or not anything names it, a library may be linked whether or not anything
/// names it, and the value of `name :: #import` is a module.
const READ_AT_LOAD: &[&str] = &["program_export", "library", "system_library", "import"];

/// Directives `parse_decl_suffix` reads after a value, which a deferred value must not take.
const DECL_SUFFIX: &[&str] = &[
    "align",
    "elsewhere",
    "no_reset",
    "deprecated",
    "program_export",
    "type_info_none",
];

impl Parser<'_> {
    /// At the `{` of a procedure body: step over it to its matching `}` and return it deferred,
    /// when this parse defers bodies and nothing at load time needs this one. A body that
    /// `#import`s is parsed now, since its imports join the module's when the file loads.
    pub(super) fn defer_body(&mut self) -> Option<DeferredBody> {
        self.deferred.as_ref()?;

        if self.recovery.is_some() || self.in_code_stmt {
            return None;
        }

        let open = self.pos;
        let mut depth = 0usize;
        let mut close = None;

        for (i, token) in crate::work::counted(&self.toks[open..]).enumerate() {
            match &token.tok {
                Tok::Punct(P::LBrace | P::DotBrace) => depth += 1,
                Tok::Punct(P::RBrace) => {
                    depth -= 1;

                    if depth == 0 {
                        close = Some(open + i);
                        break;
                    }
                }
                Tok::Directive(name) if name.as_str() == "import" => return None,
                Tok::Eof => return None,
                _ => {}
            }
        }

        let close = close?;
        let body = DeferredBody {
            range: DeferredRange::new(self, open, close)?,
            parsed: OnceLock::new(),
        };

        self.pos = close + 1;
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
        self.deferred.as_ref()?;

        if self.recovery.is_some()
            || self.in_code_stmt
            || self.depth != self.file_level_depth
            || decl.kind != DeclKind::Const
            || decl.names.len() != 1
            || decl.using
            || decl.as_
            || decl.backtick
            || decl.rare.is_some()
            || self.pending_operator.is_some()
        {
            return None;
        }

        let first = self.pos;
        let aggregate = match self.kw() {
            Some("struct" | "union") => return None,
            Some("enum" | "enum_flags") => true,
            _ => false,
        };
        let mut depth = 0usize;
        let mut last = None;

        for (i, token) in crate::work::counted(&self.toks[first..]).enumerate() {
            let at = first + i;

            match &token.tok {
                Tok::Punct(P::LParen | P::LBracket | P::DotBracket | P::DotBrace) => {
                    depth += 1;
                }
                Tok::Punct(P::LBrace) if depth == 0 && !aggregate => return None,
                Tok::Punct(P::LBrace) => depth += 1,
                Tok::Punct(P::RParen | P::RBracket) => depth = depth.checked_sub(1)?,
                Tok::Punct(P::RBrace) => {
                    depth = depth.checked_sub(1)?;

                    if depth == 0 && aggregate {
                        last = Some(at);
                        break;
                    }
                }
                Tok::Punct(P::Semi) if depth == 0 => {
                    last = Some(at.checked_sub(1).filter(|&l| l >= first)?);
                    break;
                }
                Tok::Punct(P::Comma) if depth == 0 => return None,
                Tok::Note(_) if depth == 0 => return None,
                Tok::Directive(name)
                    if READ_AT_LOAD.contains(&name.as_str())
                        || (depth == 0 && DECL_SUFFIX.contains(&name.as_str())) =>
                {
                    return None;
                }
                Tok::Str(_)
                    if self.src.as_bytes().get(token.span.start as usize) == Some(&b'#') =>
                {
                    return None;
                }
                Tok::Eof => return None,
                _ => {}
            }
        }

        let last = last?;

        // A full parse reads an operator after the body as more of the expression, and a
        // directive on the same line as a declaration flag.
        if aggregate {
            let next = &self.toks[last + 1];
            let ends = match &next.tok {
                Tok::Punct(P::Semi | P::RBrace) | Tok::Eof | Tok::Note(_) => true,
                Tok::Ident(_) | Tok::Directive(_) => next.newline_before,
                _ => false,
            };

            if !ends {
                return None;
            }
        }

        let value = DeferredValue {
            range: DeferredRange::new(self, first, last)?,
            parsed: OnceLock::new(),
        };

        self.pos = last + 1;
        Some(value)
    }
}
