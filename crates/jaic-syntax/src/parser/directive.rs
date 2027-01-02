//! `#directive` expressions.
use std::sync::Arc;

use super::expr::mk;
use super::stmt::stmt;
use super::{PResult, Parser};
use crate::ast::{
    BakeKind, Block, CodeBody, DirectiveKind, Expr, ExprKind, Ident, InsertExpr, Notes, RunBody,
    ScopeValue, Stmt, StmtKind, TypeModifier, UnknownDirective,
};
use crate::diagnostics::Code;
use crate::directive_flags;
use crate::lexer::{P, Tok};
use crate::macros::raw_enum;

/// `,name` or `,name(expr)` after a directive, e.g. `#run,stallable` or `#insert,scope(x)`.
pub(super) struct DirectiveFlag {
    pub name: Ident,
    pub arg: Option<Expr>,
}

raw_enum! {
    /// A `#directive` the parser reads in expression position.
    pub(super) enum Directive by name {
        CallerLocation = "caller_location",
        CallerCode = "caller_code",
        ScopeCaller = "scope_caller",
        ScopeCurrent = "scope_current",
        ScopeIdent = "scope_ident",
        ScopeParent = "scope_parent",
        ScopeMake = "scope_make",
        File = "file",
        Line = "line",
        Filepath = "filepath",
        This = "this",
        CompileTime = "compile_time",
        Run = "run",
        Code = "code",
        Insert = "insert",
        Assert = "assert",
        Type = "type",
        Ifx = "ifx",
        Char = "char",
        Location = "location",
        ProcedureName = "procedure_name",
        BakeArguments = "bake_arguments",
        BakeConstants = "bake_constants",
        DynamicSpecialize = "dynamic_specialize",
        ProcedureOfCall = "procedure_of_call",
        Bytes = "bytes",
        Exists = "exists",
        String = "string",
        Asm = "asm",
    }
}

impl Directive {
    /// Whether the directive begins an expression (`#char "a"`, `#run f()`) rather than being a
    /// flag on the statement it follows. `#assert` and `#asm` are statements there.
    fn starts_expr(self) -> bool {
        !matches!(self, Directive::Assert | Directive::Asm)
    }
}

/// Whether `#name` begins an expression rather than flagging the statement it follows.
pub(super) fn directive_starts_expr(name: &str) -> bool {
    Directive::from_name(name).is_some_and(Directive::starts_expr)
}

impl Parser<'_> {
    pub(super) fn parse_directive_expr(&mut self, name: &str) -> PResult<Expr> {
        let start = self.span();

        if name == "import" {
            return self.parse_import_expr(start);
        }

        // `#no_abc expr`, `#no_aoc expr`: the checks are off while `expr` is evaluated.
        if matches!(name, "no_abc" | "no_aoc") {
            return self.parse_check_flags_expr(start);
        }

        let Some(directive) = Directive::from_name(name) else {
            return self.parse_unknown_directive();
        };

        match directive {
            Directive::CallerLocation => self.parse_leaf_directive(start, ExprKind::CallerLocation),
            Directive::CallerCode => self.parse_leaf_directive(start, ExprKind::CallerCode),
            Directive::ScopeCaller => {
                self.parse_leaf_directive(start, ExprKind::ScopeValue(ScopeValue::Caller))
            }
            Directive::ScopeCurrent => {
                self.parse_leaf_directive(start, ExprKind::ScopeValue(ScopeValue::Current))
            }
            Directive::ScopeIdent => self.parse_scope_ident(start),
            Directive::ScopeParent => self.parse_scope_operand(start, ScopeValue::Parent),
            Directive::ScopeMake => self.parse_scope_operand(start, ScopeValue::Make),
            Directive::File => self.parse_leaf_directive(start, ExprKind::File),
            Directive::Line => self.parse_leaf_directive(start, ExprKind::Line),
            Directive::Filepath => self.parse_leaf_directive(start, ExprKind::Filepath),
            Directive::This => self.parse_leaf_directive(start, ExprKind::This),
            Directive::CompileTime => self.parse_leaf_directive(start, ExprKind::CompileTime),
            Directive::Run => self.parse_run(),
            Directive::Code => self.parse_code(),
            Directive::Insert => self.parse_insert_expr(),
            Directive::Assert => self.parse_assert_expr(),
            Directive::Type => self.parse_type_directive(),
            Directive::Ifx => self.parse_ifx(true),
            Directive::Char => self.parse_char(),
            Directive::Location => self.parse_optional_operand(start, ExprKind::Location),
            Directive::ProcedureName => self.parse_optional_operand(start, ExprKind::ProcedureName),
            Directive::BakeArguments => self.parse_bake(BakeKind::Arguments),
            Directive::BakeConstants => self.parse_bake(BakeKind::Constants),
            Directive::DynamicSpecialize => self.parse_bake(BakeKind::DynamicSpecialize),
            Directive::ProcedureOfCall => self.parse_operand(start, ExprKind::ProcedureOfCall),
            Directive::Bytes => self.parse_operand(start, ExprKind::Bytes),
            Directive::Exists => self.parse_exists(),
            Directive::Asm => self.parse_asm(),
            // The lexer reads `#string` text itself; a stray `#string` token is unknown here.
            Directive::String => self.parse_unknown_directive(),
        }
    }

    /// `#no_abc source[i]`: the expression as a block value with those checks off.
    fn parse_check_flags_expr(&mut self, start: crate::source::Span) -> PResult<Expr> {
        let mut flags = Vec::new();

        self.skip_check_flags(&mut flags);

        let inner = self.parse_expr()?;
        let span = start.to(inner.span);

        Ok(mk(
            ExprKind::Block(Box::new(Block {
                stmts: vec![stmt(StmtKind::Expr(inner), span)],
                span,
                checks_off: super::stmt::check_bits(&flags),
            })),
            span,
        ))
    }

    /// `(#import "Basic").print(...)`: the import is declared under a hidden name just before
    /// the statement that uses it, and the expression names that.
    fn parse_import_expr(&mut self, start: crate::source::Span) -> PResult<Expr> {
        let name = Ident {
            name: crate::intern::Sym::intern(&format!(
                "{}{}",
                crate::ast::EXPRESSION_IMPORT_PREFIX,
                start.start
            )),
            span: start,
        };
        let import = self.parse_import(Some(name), start)?;

        self.hoisted.push(import);
        Ok(mk(ExprKind::Ident(name.name), start.to(self.prev_span())))
    }

    /// A directive that is a whole expression on its own, as `#line`.
    fn parse_leaf_directive(
        &mut self,
        start: crate::source::Span,
        kind: ExprKind,
    ) -> PResult<Expr> {
        self.bump();
        Ok(mk(kind, start))
    }

    /// `#scope_ident(name)`.
    fn parse_scope_ident(&mut self, start: crate::source::Span) -> PResult<Expr> {
        self.bump();
        self.expect(P::LParen, "after `#scope_ident`")?;
        let name = self.ident("as the name `#scope_ident` looks up")?;
        let end = self.expect(P::RParen, "after the `#scope_ident` name")?;

        Ok(mk(
            ExprKind::ScopeValue(ScopeValue::Ident(name)),
            start.to(end),
        ))
    }

    /// `#scope_parent(x)` and `#scope_make(x)`: a directive with one parenthesized operand.
    fn parse_scope_operand(
        &mut self,
        start: crate::source::Span,
        ctor: fn(Box<Expr>) -> ScopeValue,
    ) -> PResult<Expr> {
        self.bump();
        self.expect(P::LParen, "after the directive")?;
        let operand = self.parse_expr()?;
        let end = self.expect(P::RParen, "after the directive operand")?;

        Ok(mk(
            ExprKind::ScopeValue(ctor(Box::new(operand))),
            start.to(end),
        ))
    }

    /// The flags written directly after `#directive`, with no space before the comma.
    pub(super) fn parse_directive_flags(&mut self, directive: &str) -> PResult<Vec<DirectiveFlag>> {
        let mut flags = Vec::new();

        // `#run,stallable`: a comma with a space after it begins a flag only when a flag of the
        // directive follows (`#type, distinct u64`, but `#file, line`).
        while self.at(P::Comma)
            && self.span().start == self.prev_span().end
            && let Some(word) = self.kw_at(1)
            && (self.token_at(1).span.start == self.span().end
                || directive_flags::find(directive, word).is_some())
        {
            self.bump();
            let name = self.ident("as a directive flag")?;
            let Some(flag) = self.check_directive_flag(directive, name)? else {
                continue;
            };
            let arg = if flag.operand
                && self.at(P::LParen)
                && self.span().start == self.prev_span().end
            {
                self.bump();
                let arg = if self.at(P::RParen) {
                    None
                } else {
                    Some(self.parse_expr()?)
                };

                self.expect(P::RParen, "after the directive flag argument")?;
                arg
            } else {
                None
            };

            flags.push(DirectiveFlag {
                name,
                arg,
            });

            if flag.last {
                break;
            }
        }

        Ok(flags)
    }

    /// The flag `name` of `#directive`. One it does not take is an error, which the editor keeps
    /// beside the rest of the statement (`None`).
    fn check_directive_flag(
        &mut self,
        directive: &str,
        name: Ident,
    ) -> PResult<Option<directive_flags::Flag>> {
        let flag = directive_flags::find(directive, name.name.as_str());

        if flag.is_none() {
            let error = directive_flags::unknown(directive, name.name.as_str(), name.span);

            match self.recovery.as_mut() {
                Some(errors) => errors.push(error),
                None => return Err(error),
            }
        }

        Ok(flag)
    }

    fn parse_run(&mut self) -> PResult<Expr> {
        self.parse_run_with(false)
    }

    /// `#run`; at statement level (`allow_stmt`) the operand may also be an assignment or declaration.
    pub(super) fn parse_run_with(&mut self, allow_stmt: bool) -> PResult<Expr> {
        let start = self.bump();
        let flags = self
            .parse_directive_flags("run")?
            .into_iter()
            .map(|f| f.name)
            .collect();
        let body = if self.at(P::LBrace) {
            RunBody::Block(self.parse_block()?)
        } else if self.at(P::Arrow) {
            // `#run -> T { ... }`: run an anonymous procedure and use its result.
            let proc = self.parse_proc_expr(crate::ast::CallHintFlag::default())?;
            let span = proc.span;

            RunBody::Expr(mk(
                ExprKind::Call {
                    callee: Box::new(proc),
                    args: Vec::new().into(),
                    hint: crate::ast::CallHint::None,
                },
                span,
            ))
        } else if allow_stmt {
            match self.parse_simple_stmt()? {
                crate::ast::Stmt {
                    kind: StmtKind::Expr(expr),
                    ..
                } => RunBody::Expr(expr),
                other => {
                    let span = other.span;

                    RunBody::Block(Block {
                        stmts: vec![other],
                        span,
                        checks_off: crate::ast::CheckBits::NONE,
                    })
                }
            }
        } else {
            RunBody::Expr(self.parse_expr()?)
        };
        let end = self.prev_span();

        Ok(mk(
            ExprKind::Run {
                body: Arc::new(body),
                flags,
            },
            start.to(end),
        ))
    }

    fn parse_code(&mut self) -> PResult<Expr> {
        let start = self.bump();
        let flags = self.parse_directive_flags("code")?;
        let body = if flags.iter().any(|flag| flag.name.name.as_str() == "null") {
            // `#code,null`: the empty code value.
            CodeBody::Null(mk(ExprKind::Null, start))
        } else if self.at(P::LBrace) {
            let outer = std::mem::replace(&mut self.code_in_args, self.in_list);
            let block = self.parse_block();

            self.code_in_args = outer;
            CodeBody::Block(block?)
        } else if self.at_directive("add_context") {
            CodeBody::Stmt(self.parse_add_context_core()?)
        } else {
            // `#code a := 1` and `#code x = x + 1` are statements without a terminator;
            // `#code if x == { ... }` (match-jai) is a whole statement.
            let stmt = if self.at_kw("case") {
                // `#code case 1; stmts` takes the statements up to the closing `}`.
                let case = self.parse_case()?;
                let span = case.span;

                Stmt {
                    kind: StmtKind::Case(Arc::new(case)),
                    span,
                    notes: Notes::default(),
                }
            } else if let Some(make) = self.kw().and_then(|word| match word {
                "break" => Some(StmtKind::Break as fn(Option<Ident>) -> StmtKind),
                "continue" => Some(StmtKind::Continue),
                "remove" => Some(StmtKind::Remove),
                _ => None,
            }) {
                // `#code continue` is the jump itself; a following `;` belongs to the
                // enclosing statement, as with `return` below.
                let start = self.bump();
                let label = if matches!(self.tok(), Tok::Ident(_)) {
                    Some(self.ident("as label")?)
                } else {
                    None
                };

                Stmt {
                    kind: make(label),
                    span: start.to(self.prev_span()),
                    notes: Notes::default(),
                }
            } else if ["if", "while", "for", "return", "defer", "using"]
                .iter()
                .any(|k| self.at_kw(k))
                || (self.at(P::Backtick) && matches!(self.kw_at(1), Some("return" | "defer")))
            {
                let saved = std::mem::replace(&mut self.in_code_stmt, true);
                let stmt = self.parse_stmt();

                self.in_code_stmt = saved;
                let stmt = stmt?;

                // `x := #code return 1;`: the `;` ends the enclosing statement (in
                // `f(#code using x;)` it is the code's own).
                if self.at_prev(P::Semi) && !matches!(self.tok(), Tok::Punct(P::RParen | P::Comma))
                {
                    self.pos -= 1;
                }

                stmt
            } else {
                self.parse_simple_stmt()?
            };

            match stmt.kind {
                StmtKind::Expr(expr) => CodeBody::Expr(expr),
                _ => CodeBody::Stmt(stmt),
            }
        };
        let end = self.prev_span();

        let typed = flags.iter().any(|flag| flag.name.name.as_str() == "typed");

        Ok(mk(ExprKind::Code(Arc::new(body), typed), start.to(end)))
    }

    fn parse_insert_expr(&mut self) -> PResult<Expr> {
        let start = self.bump();
        let (flags, scope) = Self::split_insert_flags(self.parse_directive_flags("insert")?);
        let replacements = self.parse_insert_replacements()?;

        self.reject_replacements_after_the_code()?;
        let value = self.parse_expr()?;
        let span = start.to(value.span);
        let kind = ExprKind::Insert(Box::new(InsertExpr {
            value,
            flags,
            scope,
            replacements,
        }));

        Ok(mk(kind, span))
    }

    /// `#insert body(break = break)` passes the replacements to `body`; they go before the code.
    pub(super) fn reject_replacements_after_the_code(&self) -> PResult<()> {
        if !(matches!(self.tok_at(0), Tok::Ident(_))
            && self.at_n(1, P::LParen)
            && matches!(self.kw_at(2), Some("break" | "continue" | "remove"))
            && self.at_n(3, P::Eq))
        {
            return Ok(());
        }

        let word = self.kw_at(2).unwrap_or("break");

        Err(self
            .error(
                Code::ParseExpectedToken,
                "expected the replacements of `#insert` before the code, found them after it",
            )
            .with_help(format!("write `#insert ({word} = ...) body;`")))
    }

    /// `#insert (remove = {..}, break = break x) code`: replacements for `#insert`ed identifiers.
    pub(super) fn parse_insert_replacements(&mut self) -> PResult<Vec<crate::ast::Arg>> {
        if !(self.at(P::LParen) && matches!(self.tok_at(1), Tok::Ident(_)) && self.at_n(2, P::Eq)) {
            return Ok(Vec::new());
        }

        self.bump();
        let replacements = self.list(|p| {
            while !p.at(P::RParen) {
                let name = p.ident("as replacement name")?;

                p.expect(P::Eq, "after the replacement name")?;
                let value = p.parse_replacement_value()?;

                p.item(crate::ast::Arg {
                    name: Some(name),
                    target: None,
                    context: false,
                    spread: false,
                    value,
                });

                if !p.eat(P::Comma) {
                    break;
                }
            }

            Ok(())
        })?;

        self.expect(P::RParen, "to end the `#insert` replacements")?;
        Ok(replacements)
    }

    /// A replacement is an expression, a block, or a jump statement such as `break outer` or `remove`.
    fn parse_replacement_value(&mut self) -> PResult<Expr> {
        let jump = match self.kw() {
            Some("break") => Some(StmtKind::Break as fn(Option<Ident>) -> StmtKind),
            Some("continue") => Some(StmtKind::Continue as fn(Option<Ident>) -> StmtKind),
            Some("remove") => Some(StmtKind::Remove as fn(Option<Ident>) -> StmtKind),
            _ => None,
        };
        let Some(make) = jump else {
            return self.parse_expr();
        };
        let start = self.bump();
        let label = if matches!(self.tok(), Tok::Ident(_)) {
            Some(self.ident("as label")?)
        } else {
            None
        };
        let span = start.to(self.prev_span());

        Ok(mk(
            ExprKind::Block(Box::new(Block {
                stmts: vec![super::stmt::stmt(make(label), span)],
                span,
                checks_off: crate::ast::CheckBits::NONE,
            })),
            span,
        ))
    }

    /// `#assert cond "message"` in expression position becomes a block holding the assert statement.
    fn parse_assert_expr(&mut self) -> PResult<Expr> {
        let assert = self.parse_assert_core()?;
        let span = assert.span;

        Ok(mk(
            ExprKind::Block(Box::new(Block {
                stmts: vec![assert],
                span,
                checks_off: crate::ast::CheckBits::NONE,
            })),
            span,
        ))
    }

    /// Separates plain flags from the `scope(expr)` argument.
    pub(super) fn split_insert_flags(flags: Vec<DirectiveFlag>) -> (Vec<Ident>, Option<Expr>) {
        let mut names = Vec::new();
        let mut scope = None;

        for flag in flags {
            match flag.arg {
                Some(arg) if flag.name.name.as_str() == "scope" => scope = Some(arg),
                _ => names.push(flag.name),
            }
        }

        (names, scope)
    }

    fn parse_type_directive(&mut self) -> PResult<Expr> {
        let start = self.bump();
        let mut modifier = TypeModifier::Plain;

        for flag in self.parse_directive_flags("type")? {
            match flag.name.name.as_str() {
                "distinct" => modifier = TypeModifier::Distinct,
                "isa" => modifier = TypeModifier::Isa,
                _ => {}
            }
        }

        // `#type (...)` is always a procedure type: `#type (*T)` takes one `*T` argument.
        let ty = if self.at(P::LParen) {
            self.parse_proc_expr(crate::ast::CallHintFlag::None)?
        } else {
            self.parse_unary()?
        };
        let mut span = start.to(ty.span);
        let mut from = Vec::new();

        // `#type,isa s32 #from(s32, u32)`: the types it takes as its own bits.
        if self.at_directive("from") {
            self.bump();
            self.expect(P::LParen, "after `#from`")?;

            loop {
                from.push(self.parse_expr()?);

                if !self.eat(P::Comma) || self.at(P::RParen) {
                    break;
                }
            }

            let close = self.expect(P::RParen, "after the types of `#from`")?;

            span = start.to(close);
        }

        Ok(mk(
            ExprKind::TypeDirective {
                modifier,
                ty: Box::new(ty),
                from: from.into(),
            },
            span,
        ))
    }

    fn parse_char(&mut self) -> PResult<Expr> {
        let start = self.bump();
        let (bytes, span) = self.string_lit("after `#char`")?;
        let value = if let Some(value) = crate::lexicon::char_literal_value(&bytes) {
            value
        } else {
            let error = crate::diagnostics::Diagnostic::new(
                Code::ParseCharNeedsString,
                span,
                format!(
                    "`#char` needs a string of exactly one character, found {} bytes",
                    bytes.len()
                ),
            );
            // The editor keeps the literal as its first byte, so the error stays on the
            // string and the declaration it initializes still declares its name.
            let Some(errors) = self.recovery.as_mut() else {
                return Err(error);
            };

            errors.push(error);
            bytes.first().map_or(0, |&b| u32::from(b))
        };

        Ok(mk(ExprKind::Char(value), start.to(span)))
    }

    /// `#directive` or `#directive(expr)`.
    fn parse_optional_operand(
        &mut self,
        start: crate::source::Span,
        ctor: fn(Option<Box<Expr>>) -> ExprKind,
    ) -> PResult<Expr> {
        self.bump();
        let mut end = start;
        let mut operand = None;

        if self.at(P::LParen) && self.span().start == self.prev_span().end {
            self.bump();

            if !self.at(P::RParen) {
                operand = Some(Box::new(self.parse_expr()?));
            }

            end = self.expect(P::RParen, "to close the directive operand")?;
        }

        Ok(mk(ctor(operand), start.to(end)))
    }

    /// `#directive operand` where the operand is a unary expression.
    fn parse_operand(
        &mut self,
        start: crate::source::Span,
        ctor: fn(Box<Expr>) -> ExprKind,
    ) -> PResult<Expr> {
        self.bump();
        let operand = self.parse_unary()?;
        let span = start.to(operand.span);

        Ok(mk(ctor(Box::new(operand)), span))
    }

    fn parse_exists(&mut self) -> PResult<Expr> {
        let start = self.bump();

        self.expect(P::LParen, "after `#exists`")?;
        let operand = self.parse_expr()?;
        let other = if self.eat(P::Comma) {
            Some(Box::new(self.parse_expr()?))
        } else {
            None
        };
        let end = self.expect(P::RParen, "after the `#exists` operands")?;

        if !is_name_chain(&operand) {
            self.note_lenient(crate::diagnostics::Code::ExistsOnExpression, operand.span);
        }

        Ok(mk(
            ExprKind::Exists(Box::new(operand), other),
            start.to(end),
        ))
    }

    /// `#bake_arguments f(a = 1)`, `#bake_constants f(T = int)` or `#dynamic_specialize P(n = 2)`.
    fn parse_bake(&mut self, kind: BakeKind) -> PResult<Expr> {
        let start = self.bump();
        let operand = self.parse_unary()?;
        let span = start.to(operand.span);

        let ExprKind::Call {
            callee,
            args,
            ..
        } = operand.kind
        else {
            let (name, example) = match kind {
                BakeKind::Arguments => ("#bake_arguments", "#bake_arguments f(a = 1)"),
                BakeKind::Constants => ("#bake_constants", "#bake_constants f(T = int)"),
                BakeKind::DynamicSpecialize => {
                    ("#dynamic_specialize", "#dynamic_specialize Pair(T = int)")
                }
            };

            return Err(crate::diagnostics::Diagnostic::new(
                Code::ParseExpectedCall,
                operand.span,
                format!("expected a call after `{name}`"),
            )
            .with_help(format!(
                "write the call that fixes the arguments, such as `{example}`"
            )));
        };

        Ok(mk(
            ExprKind::Bake {
                callee,
                args,
                kind,
            },
            span,
        ))
    }

    /// At `,flag,flag "string"`: flags that belong to the directive rather than to an argument list.
    fn flags_before_string_ahead(&mut self) -> bool {
        let mut i = 0;

        while {
            self.ensure(i + 1);

            self.at_n(i, P::Comma) && matches!(self.tok_at(i + 1), Tok::Ident(_))
        } {
            i += 2;
        }

        self.ensure(i);

        i > 0 && matches!(self.tok_at(i), Tok::Str(_))
    }

    /// Directives the parser has no dedicated node for, with an optional string operand
    /// (`#library "x"`, `#system_library "x"`, `#foreign_library "x"`).
    fn parse_unknown_directive(&mut self) -> PResult<Expr> {
        let start = self.span();
        let Tok::Directive(sym) = *self.tok() else {
            return Err(self.expected("directive", ""));
        };

        self.bump();

        if matches!(sym.as_str(), "foreign_library" | "foreign_system_library") {
            self.note_lenient(crate::diagnostics::Code::ForeignLibrary, start);
        }

        let name = Ident {
            name: sym,
            span: start,
        };
        // A flag list that ends in the string operand may be spaced out:
        // `#library, system, link_always "Metal"`.
        let mut flags = Vec::new();

        if self.flags_before_string_ahead() {
            while self.eat(P::Comma) {
                let flag = self.ident("as a directive flag")?;

                // A directive that does not exist is the error, not its flags.
                if !crate::lexicon::is_directive(sym.as_str())
                    || self.check_directive_flag(sym.as_str(), flag)?.is_some()
                {
                    flags.push(flag);
                }
            }
        }

        // `#jaic_type long_double`: a jaic extension type, named by a bare identifier.
        let jaic_type = DirectiveKind::of(sym.as_str()) == DirectiveKind::JaicType
            && matches!(self.tok(), Tok::Ident(_));
        let operand = if matches!(self.tok(), Tok::Str(_)) || jaic_type {
            Some(self.parse_primary()?)
        } else {
            None
        };
        let end = self.prev_span();

        Ok(mk(
            ExprKind::UnknownDirective(Box::new(UnknownDirective {
                kind: DirectiveKind::of(sym.as_str()),
                name,
                flags,
                operand,
            })),
            start.to(end),
        ))
    }
}

/// A name, or names joined by `.`: the only operand `#exists` takes.
fn is_name_chain(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Ident(..) | ExprKind::Context => true,
        ExprKind::Member(base, ..) | ExprKind::Backtick(base) => is_name_chain(base),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parsed_directives_are_in_the_table() {
        for directive in Directive::ALL {
            let name = directive.name();

            assert!(
                crate::lexicon::DIRECTIVES.iter().any(|d| d.name == name),
                "{name}"
            );
        }
    }
}
