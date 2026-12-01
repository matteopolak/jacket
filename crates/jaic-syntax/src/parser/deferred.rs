//! Procedure bodies parsed on first use.
//!
//! `parse_file_for_target` reads the standard library, which is tested to parse on every
//! platform, and most of whose procedures a program never calls. It steps over each body from
//! its `{` to the matching `}` in the token list, and keeps the token range. The body is parsed
//! from those tokens the first time anything asks for it ([`crate::ast::ProcLit::body`]), with
//! the parser state the file's parse had at the `{`, so the tree is the one a full parse builds
//! (apart from `AstId`s, which are numbered in creation order).
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};

use super::{Parser, PlatformTarget};
use crate::ast::{Block, CheckBits, ParsedLeniency};
use crate::diagnostics::Diagnostic;
use crate::lexer::{P, Tok, Token};
use crate::source::{FileId, Span};

/// The text and tokens of a file whose bodies are parsed on first use, shared by those bodies.
pub(crate) struct BodySource {
    text: Arc<str>,
    /// Every token of the file, set when the file's parse ends.
    tokens: OnceLock<Box<[Token]>>,
    /// The file the parsed bodies' spans name: the one the tokens were lexed in, until
    /// `relocate` moves the file.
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
        let _ = self.tokens.set(tokens.into_boxed_slice());
    }
}

/// The parser state a body's parse starts from: what the file's parse had at its `{` (with
/// the file's target, which `BodySource` keeps). Each is at most `MAX_NESTING`.
#[derive(Clone, Copy)]
struct BodyContext {
    depth: u16,
    static_if_depth: u16,
    file_level_depth: u16,
}

/// A procedure body stepped over while its file was parsed.
#[derive(Clone)]
pub(crate) struct DeferredBody {
    source: Arc<BodySource>,
    /// Token indices of the `{` and the matching `}`.
    open: u32,
    close: u32,
    span: Span,
    context: BodyContext,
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
        Span {
            file: self.file(),
            ..self.span
        }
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
        FileId(self.source.file.load(Ordering::Relaxed))
    }

    /// Make the body's spans, and those of every body of its file, name `file` once parsed.
    pub(crate) fn move_to(&self, file: FileId) {
        self.source.file.store(file.0, Ordering::Relaxed);
    }

    fn parse(&self) -> ParsedBody {
        let Some(tokens) = self.source.tokens.get() else {
            unreachable!("a body is reached only once its file's parse has ended")
        };
        let file = self.file();
        let range = &tokens[self.open as usize..=self.close as usize];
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
                start: self.span.end,
                end: self.span.end,
            },
            newline_before: false,
        });

        let mut parser = Parser::new(&self.source.text, toks);

        parser.depth = self.context.depth.into();
        parser.static_if_depth = self.context.static_if_depth.into();
        parser.file_level_depth = self.context.file_level_depth.into();
        parser.platform = self.source.platform;

        let block = parser.parse_proc_body().and_then(|block| {
            if parser.at_eof() {
                Ok(block)
            } else {
                Err(parser.expected("the end of the body", ""))
            }
        });
        let span = self.span();

        match block {
            Ok(block) => ParsedBody {
                block,
                error: None,
                lenient: parser.lenient,
            },
            Err(error) => ParsedBody {
                block: Block {
                    stmts: Vec::new(),
                    span,
                    checks_off: CheckBits::NONE,
                },
                error: Some(Box::new(error)),
                lenient: parser.lenient,
            },
        }
    }
}

impl Parser<'_> {
    /// At the `{` of a procedure body: step over it to its matching `}` and return it deferred,
    /// when this parse defers bodies and nothing at load time needs this one. A body that
    /// `#import`s is parsed now, since its imports join the module's when the file loads.
    pub(super) fn defer_body(&mut self) -> Option<DeferredBody> {
        let source = self.deferred.as_ref()?;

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
            source: source.clone(),
            open: u32::try_from(open).ok()?,
            close: u32::try_from(close).ok()?,
            span: self.toks[open].span.to(self.toks[close].span),
            context: BodyContext {
                depth: u16::try_from(self.depth).ok()?,
                static_if_depth: u16::try_from(self.static_if_depth).ok()?,
                file_level_depth: u16::try_from(self.file_level_depth).ok()?,
            },
            parsed: OnceLock::new(),
        };

        self.pos = close + 1;
        Some(body)
    }
}
