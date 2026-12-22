//! Source facts come from the `jaic` lexer and parser; no evaluator runs here.

use jaic::diagnostics::{Diagnostic as CompilerDiagnostic, Severity};
use jaic::intern::Sym;
use jaic::lexer::{P, Tok};
use jaic::parser::Syntax;
use jaic::parser::ide_facts::{self, Visibility};

use crate::{
    Diagnostic, DiagnosticCode, DiagnosticSeverity, DocumentUri, Limits, SymbolKind,
    position::LineIndex,
};

mod outline;
mod symbols;

pub(crate) use outline::Section;

/// Byte range into the document text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub(crate) fn new(start: usize, end: usize) -> Self {
        Self {
            start,
            end,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TokenKind {
    Ident,
    Keyword,
    String,
    Number,
    /// `#directive` or `@note`.
    Directive,
    Dot,
    Punctuation,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Token {
    pub span: Span,
    pub kind: TokenKind,
}

impl Token {
    pub(crate) fn spelling<'a>(&self, text: &'a str) -> &'a str {
        &text[self.span.start..self.span.end]
    }
}

/// Where a declaration's symbols live: the span they are visible in, their parent symbol and
/// whether they are local or private to the file.
pub(crate) struct Placement {
    pub scope: Span,
    pub parent: Option<usize>,
    pub local: bool,
    pub private: bool,
    /// The scope directive a top-level declaration is under; `None` for any other.
    pub visibility: Option<Visibility>,
}

#[derive(Clone)]
pub(crate) struct SymbolRow {
    pub name: Sym,
    pub kind: SymbolKind,
    pub location: Span,
    pub selection: Span,
    pub scope: Span,
    pub parent: Option<usize>,
    pub local: bool,
    /// A parameter of the procedure `parent`, not a variable declared in its body.
    pub parameter: bool,
    pub file_private: bool,
    /// The scope directive a top-level declaration is under (`scope_directive`).
    pub visibility: Option<Visibility>,
    pub readonly: bool,
}

#[derive(Clone)]
pub(crate) struct Analysis {
    pub tokens: Vec<Token>,
    pub rows: Vec<SymbolRow>,
    pub diagnostics: Vec<Diagnostic>,
    pub loads: Vec<(DocumentUri, Span)>,
    pub opaque_scopes: Vec<Span>,
    /// What the outline shows besides the rows: scope sections, `#if` blocks, `#run`, ...
    pub outline: Vec<Section>,
    /// The struct rows and the type of each `using` / `#as using` member they have: the types
    /// they extend (`Session::supertypes`).
    pub bases: Vec<(usize, Sym)>,
    /// Calls with a literal format string (candidates; see `Session::format_calls`).
    pub format_calls: Vec<crate::format::FormatCall>,
    /// The procedures this document declares with a `@test` note.
    pub test_procedures: Vec<crate::test_lenses::TestProcedure>,
    /// The name of the procedure `main` this document declares at its top level.
    pub main_procedure: Option<Span>,
    /// The `$` names of each procedure this document declares.
    pub type_parameters: Vec<TypeParameter>,
    /// The compiler's tokens of the text (after parse recovery), for the features that read
    /// syntax the rows do not keep, and the lexical errors among them.
    pub syntax_tokens: std::sync::Arc<jaic::lexer::TokenList>,
    pub lex_errors: Vec<jaic::source::Span>,
    /// The lexical and syntax errors that carry suggestions, for the quick fixes.
    pub syntax_fixes: Vec<SyntaxFix>,
    /// `#load` / `#import` strings.
    pub links: Vec<jaic::project::DirectiveLink>,
    pub complete: bool,
    /// Hash and length of the text this was built from, so a session can keep it while a
    /// document is unchanged (`Session::rebuild`).
    pub key: (u64, usize),
}

/// A lexical or syntax error with what can fix it.
#[derive(Clone)]
pub(crate) struct SyntaxFix {
    pub diagnostic: Diagnostic,
    /// The byte range of the error.
    pub span: Span,
    pub suggestions: Vec<jaic::source::Suggestion>,
}

/// A name a procedure introduces with `$` (`$T`, `$$n`): it is a type parameter throughout the
/// procedure's declaration.
#[derive(Clone)]
pub(crate) struct TypeParameter {
    pub name: Sym,
    /// The name after its sigil.
    pub declaration: Span,
    pub scope: Span,
}

fn span_of(span: jaic::source::Span) -> Span {
    Span::new(span.start as usize, span.end as usize)
}

/// What the rows of a document are made with. The spans of a top-level item's tree are
/// read through the item's `frame`.
#[derive(Clone, Copy)]
struct Context<'a> {
    text: &'a str,
    limits: Limits,
    frame: jaic::parser::Frame,
}

impl Context<'_> {
    /// The span in the text of `span`, a span of the tree this context is of an item of.
    fn span(&self, span: jaic::source::Span) -> Span {
        span_of(self.frame.span(span))
    }

    fn in_frame(&self, frame: jaic::parser::Frame) -> Self {
        Self {
            frame,
            ..*self
        }
    }
}

pub(crate) fn editor_tokens(tokens: &[jaic::lexer::Token]) -> Vec<Token> {
    let mut converted = Vec::with_capacity(tokens.len());

    converted.extend(tokens.iter().filter_map(|token| {
        let kind = match &token.tok {
            Tok::Ident(name) if jaic::lexicon::is_reserved(name.as_str()) => TokenKind::Keyword,
            Tok::Ident(_) => TokenKind::Ident,
            Tok::Directive(_) | Tok::Note(_) => TokenKind::Directive,
            Tok::Int(_) | Tok::Float(_) => TokenKind::Number,
            Tok::Str(_) => TokenKind::String,
            Tok::Punct(P::Dot) => TokenKind::Dot,
            Tok::Punct(_) => TokenKind::Punctuation,
            Tok::Constant(_) | Tok::LayoutCheck | Tok::Eof => return None,
        };

        Some(Token {
            span: span_of(token.span),
            kind,
        })
    }));
    converted
}

impl Analysis {
    /// `syntax` is `text`'s; `key` is the key of the document text it was made from, which is
    /// `text` unless lexical damage was masked out of it.
    pub(crate) fn build(
        text: &str,
        key: (u64, usize),
        syntax: &Syntax,
        uri: &DocumentUri,
        limits: Limits,
    ) -> Self {
        let index = LineIndex::new(text);
        let mut result = Self {
            tokens: vec![],
            rows: vec![],
            diagnostics: vec![],
            loads: vec![],
            opaque_scopes: vec![],
            outline: vec![],
            bases: vec![],
            format_calls: vec![],
            test_procedures: vec![],
            main_procedure: None,
            type_parameters: vec![],
            syntax_tokens: std::sync::Arc::default(),
            lex_errors: vec![],
            syntax_fixes: vec![],
            links: vec![],
            complete: false,
            key,
        };
        let tokens = &syntax.lexed.tokens;
        let lex_errors = &syntax.lexed.errors;

        for error in lex_errors {
            result.compiler_diagnostic(&index, text, error, DiagnosticCode::Lexer);
        }

        result.lex_errors = lex_errors.iter().map(|e| e.span).collect();

        if let Some(past) = tokens.get(limits.tokens) {
            result.tokens = editor_tokens(&tokens[..limits.tokens]);
            result.diagnostic(
                &index,
                text,
                span_of(past.span),
                DiagnosticSeverity::Warning,
                DiagnosticCode::Limit,
                "Token budget exceeded; syntax navigation is unavailable for this version.",
            );

            return result;
        }

        if nesting(tokens) > limits.recursive_tokens {
            result.tokens = editor_tokens(tokens);
            result.format_calls = crate::format::calls(tokens, text);
            result.links = jaic::project::scan_directives(tokens, tokens.literals());
            result.diagnostic(
                &index,
                text,
                Span::new(0, 0),
                DiagnosticSeverity::Warning,
                DiagnosticCode::Limit,
                "Conservative parser recursion budget exceeded; tokens remain available.",
            );
            result.syntax_tokens = std::sync::Arc::new(jaic::lexer::TokenList::from_parts(
                tokens.to_vec(),
                tokens.literals().clone(),
            ));

            return result;
        }

        let expected_rows = (tokens.len() / 16).min(limits.rows);
        let parsed = &syntax.parse;

        result.diagnostics.retain(|d| {
            d.code != DiagnosticCode::Lexer
                || !parsed.recovered_literal_at(index.byte(text, d.range.start) as u32)
        });
        crate::semantic::note_parse(
            key,
            lex_errors
                .first()
                .or(parsed.diagnostics.first())
                .map(|d| d.span.start as usize),
        );

        for error in &parsed.diagnostics {
            result.compiler_diagnostic(&index, text, error, DiagnosticCode::Parser);
        }

        // Recovery can rescan a multiline token. All syntax consumers must use
        // those current tokens too, or an unaffected name may still look like a string.
        result.tokens = editor_tokens(&parsed.tokens);
        result.format_calls = crate::format::calls(&parsed.tokens, text);
        result.links = jaic::project::scan_directives(&parsed.tokens, parsed.tokens.literals());

        if result.tokens.len() > limits.tokens {
            let at = result.tokens[limits.tokens].span;

            result.tokens.truncate(limits.tokens);
            result.diagnostic(&index, text, at, DiagnosticSeverity::Warning, DiagnosticCode::Limit,
                "Token budget exceeded after recovery; syntax navigation is unavailable for this version.");

            return result;
        }

        result.procedure_facts(&parsed.tree);
        result.syntax_tokens = parsed.tokens.clone();
        let tree = &parsed.tree;
        let context = Context {
            text,
            limits,
            frame: jaic::parser::Frame::WHOLE,
        };

        result.rows.reserve(expected_rows);
        result.top_level(tree, uri, &index, &context);
        result.outline_of(tree, text);

        if result.rows.len() >= limits.rows {
            result.diagnostic(
                &index,
                text,
                Span::new(0, 0),
                DiagnosticSeverity::Warning,
                DiagnosticCode::Limit,
                "Declaration budget reached; navigation results are incomplete.",
            );
        } else {
            result.complete = true;
        }

        result
    }

    fn compiler_diagnostic(
        &mut self,
        index: &LineIndex,
        text: &str,
        error: &CompilerDiagnostic,
        code: DiagnosticCode,
    ) {
        let severity = match error.severity {
            Severity::Error => DiagnosticSeverity::Error,
            Severity::Warning => DiagnosticSeverity::Warning,
            Severity::Note => DiagnosticSeverity::Information,
        };
        let before = self.diagnostics.len();

        self.diagnostic(
            index,
            text,
            span_of(error.span),
            severity,
            code,
            &error.message,
        );

        for made in &mut self.diagnostics[before..] {
            made.compiler_code = Some(error.code);
        }

        if error.suggestions().is_empty() || self.diagnostics.len() == before {
            return;
        }

        if let Some(diagnostic) = self.diagnostics.last() {
            self.syntax_fixes.push(SyntaxFix {
                diagnostic: diagnostic.clone(),
                span: span_of(error.span),
                suggestions: error.suggestions().to_vec(),
            });
        }
    }

    pub(crate) fn diagnostic(
        &mut self,
        index: &LineIndex,
        text: &str,
        span: Span,
        severity: DiagnosticSeverity,
        code: DiagnosticCode,
        message: &str,
    ) {
        self.diagnostics
            .extend(diagnostic_at(index, text, span, severity, code, message));
    }

    fn add(&mut self, row: SymbolRow, context: &Context) -> Option<usize> {
        if self.rows.len() >= context.limits.rows
            || row.selection.end > context.text.len()
            || row.location.end > context.text.len()
        {
            return None;
        }

        let id = self.rows.len();

        self.rows.push(row);
        Some(id)
    }

    /// The `@test` procedures and `$` parameters of the document's procedures.
    fn procedure_facts(&mut self, tree: &jaic::parser::Tree) {
        for item in tree.top_level() {
            if let ide_facts::TopLevelKind::Decl(decl) = item.kind
                && ide_facts::decl_header(decl).is_some()
                && let Some(name) = decl.names.iter().find(|n| n.name.as_str() == "main")
            {
                self.main_procedure = Some(span_of(item.frame.span(name.span)));
            }
        }

        for procedure in tree.procedures() {
            self.test_procedures
                .extend(crate::test_lenses::TestProcedure::of(&procedure));
            let scope = span_of(procedure.span);

            self.type_parameters.extend(
                ide_facts::type_parameters(procedure.header)
                    .into_iter()
                    .map(|name| TypeParameter {
                        name: name.name,
                        declaration: span_of(procedure.frame.span(name.span)),
                        scope,
                    }),
            );
        }
    }
}

/// Deepest bracket nesting plus the longest run of prefix operators: the shapes that make a
/// recursive-descent parser recurse deeply on a small input.
fn nesting(tokens: &[jaic::lexer::Token]) -> usize {
    let (mut depth, mut deepest, mut run, mut longest) = (0usize, 0usize, 0usize, 0usize);

    for token in tokens {
        let prefix = match &token.tok {
            Tok::Punct(P::Minus | P::Bang | P::Tilde | P::Star) => true,
            Tok::Ident(name) => {
                matches!(name.as_str(), "cast" | "type_of" | "ifx" | "if" | "while")
            }
            _ => false,
        };

        run = if prefix {
            run + 1
        } else {
            0
        };
        longest = longest.max(run);

        match &token.tok {
            Tok::Punct(P::LParen | P::LBrace | P::LBracket | P::DotBrace | P::DotBracket) => {
                depth += 1;
                deepest = deepest.max(depth);
            }
            Tok::Punct(P::RParen | P::RBrace | P::RBracket) => depth = depth.saturating_sub(1),
            _ => {}
        }
    }

    deepest.max(longest)
}

/// The diagnostic `message` (cut to 2 KiB) at `span` of `text`, kept inside it; none where the
/// span has no range there.
pub(crate) fn diagnostic_at(
    index: &LineIndex,
    text: &str,
    span: Span,
    severity: DiagnosticSeverity,
    code: DiagnosticCode,
    message: &str,
) -> Option<Diagnostic> {
    let span = Span::new(span.start.min(text.len()), span.end.min(text.len()));
    let range = index.range(text, span).ok()?;
    let end = message.floor_char_boundary(message.len().min(2048));

    Some(Diagnostic {
        compiler_code: None,
        range,
        severity,
        code,
        message: message[..end].into(),
        related: Vec::new(),
    })
}
