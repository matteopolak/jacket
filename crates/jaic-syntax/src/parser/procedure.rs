//! Procedure headers, parameters, return lists, flags and lambdas.
use std::sync::Arc;

use super::expr::mk;
use super::{PResult, Parser};
use crate::ast::{
    AstId, CallHintFlag, Expr, ExprKind, Foreign, Param, ProcBits, ProcFlags, ProcHeader, ProcLit,
    Return, UsingFilter,
};
use crate::diagnostics::Code;
use crate::diagnostics::Diagnostic;
use crate::few::Few;
use crate::lexer::{P, Tok};
use crate::lexicon::{is_cast_flag, is_using_filter};
use crate::macros::raw_enum;

raw_enum! {
    /// A `#directive` that flags a procedure header.
    pub(super) enum ProcFlag by name {
        CCall = "c_call",
        NoContext = "no_context",
        Expand = "expand",
        Compiler = "compiler",
        Intrinsic = "intrinsic",
        Elsewhere = "elsewhere",
        Foreign = "foreign",
        Symmetric = "symmetric",
        CppMethod = "cpp_method",
        CppReturnTypeIsNonPod = "cpp_return_type_is_non_pod",
        RuntimeSupport = "runtime_support",
        NoDebug = "no_debug",
        NoAbc = "no_abc",
        NoAoc = "no_aoc",
        Deprecated = "deprecated",
        ProgramExport = "program_export",
        Modify = "modify",
        TypeInfoNone = "type_info_none",
        NoCall = "no_call",
        Dump = "dump",
        EntryPoint = "entry_point",
        NoAlias = "no_alias",
        CompileTime = "compile_time",
        TargetFeatures = "target_features",
    }
}

impl ProcFlag {
    /// Flags kept by name in `ProcFlags::other`.
    fn kept_by_name(self) -> bool {
        matches!(
            self,
            ProcFlag::Dump | ProcFlag::EntryPoint | ProcFlag::NoAlias | ProcFlag::CompileTime
        )
    }

    /// Whether the flag right after a `)` shows the parentheses were a procedure header. The
    /// flags kept by name also flag other things, so they do not.
    fn marks_header(self) -> bool {
        !self.kept_by_name()
    }
}

fn new_header(start: crate::source::Span, inline: CallHintFlag) -> ProcHeader {
    ProcHeader {
        id: AstId::fresh(),
        params: Vec::new(),
        returns: Vec::new(),
        flags: ProcFlags {
            inline,
            ..ProcFlags::default()
        },
        foreign: None,
        modify: Vec::new(),
        notes: Vec::new(),
        span: start,
        operator: None,
        baked: false,
    }
}

/// How far `matching_paren` scans for a `)` before it builds the table of every match. Balanced
/// code closes well inside this, so only unclosed or huge lists pay for the table.
const PAREN_SCAN: usize = 256;

/// For each token, the index of the `)` that closes it when it is a `(` that has one, else
/// `u32::MAX`.
fn paren_closes(toks: &[crate::lexer::Token]) -> Vec<u32> {
    let mut closes = vec![u32::MAX; toks.len()];
    let mut open = Vec::new();

    for (i, token) in crate::work::counted(toks).enumerate() {
        match &token.tok {
            Tok::Punct(P::LParen) => open.push(i),
            Tok::Punct(P::RParen) => {
                if let Some(opener) = open.pop() {
                    closes[opener] = i as u32;
                }
            }
            _ => {}
        }
    }

    closes
}

impl Parser<'_> {
    // -- header detection -------------------------------------------------

    /// At `(` (offset `n`): does it start a procedure header rather than a parenthesized expression?
    pub(super) fn paren_starts_header(&mut self, n: usize) -> bool {
        let Some(close) = self.matching_paren(n) else {
            return false;
        };

        self.ensure(close + 1 - self.pos);

        let after = &self.toks[(close + 1).min(self.toks.len() - 1)].tok;

        match after {
            Tok::Punct(P::Arrow | P::FatArrow) => return true,
            Tok::Directive(d)
                if ProcFlag::from_name(d.as_str()).is_some_and(ProcFlag::marks_header) =>
            {
                return true;
            }
            _ => {}
        }

        self.interior_looks_like_params(self.pos + n + 1, close)
    }

    /// Index of the `)` matching the `(` at offset `n`. A `)` further than `PAREN_SCAN` tokens
    /// away comes from a table of every match, built once per token list: a `(` that never closes
    /// would otherwise be read to the end by each statement before the next, and recovery from
    /// text being typed reaches many of them.
    pub(super) fn matching_paren(&mut self, n: usize) -> Option<usize> {
        let found = self.find_matching_paren(n);

        // The scan read every token up to the `)`, or all of them when there is none.
        self.mark_read(found.unwrap_or(self.toks.len() - 1));
        found
    }

    fn find_matching_paren(&mut self, n: usize) -> Option<usize> {
        let start = self.pos + n;

        // A parse that lexes as it goes reads on until the `)`, making the tokens it needs.
        if self.feed.is_some() {
            let mut depth = 0usize;
            let mut at = start;

            while self.reach(at) {
                crate::work::visit(1);

                match &self.toks[at].tok {
                    Tok::Punct(P::LParen) => depth += 1,
                    Tok::Punct(P::RParen) => {
                        depth = depth.saturating_sub(1);

                        if depth == 0 {
                            return Some(at);
                        }
                    }
                    Tok::Eof => return None,
                    _ => {}
                }

                at += 1;
            }

            return None;
        }

        let opens = matches!(
            self.toks.get(start).map(|t| &t.tok),
            Some(Tok::Punct(P::LParen))
        );

        if opens && self.paren_closes.get().is_none() {
            let mut depth = 0usize;

            for (i, token) in crate::work::counted(&self.toks[start..])
                .take(PAREN_SCAN)
                .enumerate()
                .map(|(i, token)| (start + i, token))
            {
                match &token.tok {
                    Tok::Punct(P::LParen) => depth += 1,
                    Tok::Punct(P::RParen) => {
                        depth -= 1;

                        if depth == 0 {
                            return Some(i);
                        }
                    }
                    Tok::Eof => return None,
                    _ => {}
                }
            }
        }

        if opens {
            let closes = self.paren_closes.get_or_init(|| paren_closes(&self.toks));

            return closes
                .get(start)
                .filter(|&&close| close != u32::MAX)
                .map(|&close| close as usize);
        }

        let mut depth = 0usize;

        for (i, token) in crate::work::counted(self.toks.get(start..).unwrap_or_default())
            .enumerate()
            .map(|(i, token)| (start + i, token))
        {
            match &token.tok {
                Tok::Punct(P::LParen) => depth += 1,
                Tok::Punct(P::RParen) => {
                    depth = depth.saturating_sub(1);

                    if depth == 0 {
                        return Some(i);
                    }
                }
                Tok::Eof => return None,
                _ => {}
            }
        }

        None
    }

    fn interior_looks_like_params(&self, from: usize, close: usize) -> bool {
        if from == close {
            return true;
        }

        let tok = |i: usize| &self.toks[i.min(close)].tok;

        match tok(from) {
            Tok::Punct(P::Dollar | P::DollarDollar | P::DotDot) => true,
            Tok::Directive(d) if d.as_str() == "discard" => true,
            Tok::Ident(name)
                if name.as_str() == "using" && matches!(tok(from + 1), Tok::Ident(_)) =>
            {
                true
            }
            // `(cast,no_check(T) x ...)` is an expression, not `(cast, ...)` parameters.
            Tok::Ident(name) if name.as_str() == "cast" => false,
            Tok::Ident(_)
                if matches!(
                    tok(from + 1),
                    Tok::Punct(P::Colon | P::ColonEq | P::ColonColon | P::Comma)
                ) =>
            {
                true
            }
            Tok::Directive(_) => false,
            _ => self.has_top_level_comma(from, close),
        }
    }

    pub(super) fn has_top_level_comma(&self, from: usize, close: usize) -> bool {
        let mut depth = 0usize;
        // The comma in a cast modifier (`-cast,no_check(int) x`, `xx,trunc v`) separates nothing.
        let cast_modifier = |i: usize| {
            let word = |j: usize| match &self.toks[j].tok {
                Tok::Ident(name) => Some(name.as_str()),
                _ => None,
            };

            i > 0
                && i + 1 < self.toks.len()
                && word(i - 1).is_some_and(|w| w == "cast" || w == "xx" || is_cast_flag(w))
                && word(i + 1).is_some_and(is_cast_flag)
        };

        for (i, token) in crate::work::counted(&self.toks[from..close]).enumerate() {
            match &token.tok {
                Tok::Punct(P::LParen | P::LBracket | P::LBrace | P::DotBrace | P::DotBracket) => {
                    depth += 1;
                }
                Tok::Punct(P::RParen | P::RBracket | P::RBrace) => depth = depth.saturating_sub(1),
                Tok::Punct(P::Comma) if depth == 0 && !cast_modifier(from + i) => return true,
                _ => {}
            }
        }

        false
    }

    // -- procedure literals and types ---------------------------------------

    /// A procedure literal or type starting at `(` or `->`.
    pub(super) fn parse_proc_expr(&mut self, inline: CallHintFlag) -> PResult<Expr> {
        // Parameters and the body start afresh; a literal's own return type does not (below).
        let in_return_type = std::mem::take(&mut self.in_return_type);
        let result = self.parse_proc_expr_in(inline, in_return_type);

        self.in_return_type = in_return_type;
        result
    }

    fn parse_proc_expr_in(&mut self, inline: CallHintFlag, in_return_type: bool) -> PResult<Expr> {
        let start = self.span();
        let mut header = new_header(start, inline);

        header.operator = self.pending_operator.take();

        if self.eat(P::LParen) {
            header.params = self.parse_params(P::RParen)?;
        }

        if self.at(P::FatArrow) {
            return self.finish_lambda(header, start);
        }

        if self.eat(P::Arrow) {
            self.in_return_type = true;
            let returns = self.parse_returns();

            self.in_return_type = false;
            header.returns = returns?;
        }

        self.parse_proc_flags(&mut header)?;
        header.span = start.to(self.prev_span());
        let has_external_body = header.foreign.is_some()
            || header.flags.compiler()
            || header.flags.intrinsic()
            || header.flags.elsewhere.is_some();
        let header = Arc::new(header);

        if self.at(P::LBrace) && in_return_type {
            let error = Diagnostic::new(
                Code::ParseProcedureTypeReturn,
                header.span,
                "a procedure type in a return type must be parenthesised before the body",
            )
            .with_help("write the return type in parentheses: `-> ((A, B) -> C) {`");
            // The editor reads it as parenthesised, so the outer procedure keeps its body.
            let Some(errors) = self.recovery.as_mut() else {
                return Err(error);
            };

            errors.push(error);
            let span = header.span;

            return Ok(mk(ExprKind::ProcType(header), span));
        }

        if self.at(P::LBrace) {
            if let Some(body) = self.defer_body() {
                let span = start.to(body.span());

                return Ok(mk(
                    ExprKind::Proc(Arc::new(ProcLit::deferred(header, body))),
                    span,
                ));
            }

            let body = self.parse_proc_body()?;
            let span = start.to(body.span);

            return Ok(mk(
                ExprKind::Proc(Arc::new(ProcLit::new(header, Some(body)))),
                span,
            ));
        }

        let span = header.span;

        if has_external_body {
            return Ok(mk(
                ExprKind::Proc(Arc::new(ProcLit::new(header, None))),
                span,
            ));
        }

        Ok(mk(ExprKind::ProcType(header), span))
    }

    /// `x => body` (the current token is the parameter name).
    pub(super) fn parse_lambda(&mut self) -> PResult<Expr> {
        let start = self.span();
        let name = self.ident("as lambda parameter")?;
        let mut header = new_header(start, CallHintFlag::None);

        header.params.push(Param {
            name: Some(name),
            baked: false,
            auto_bake: false,
            using: false,
            using_filter: None,
            discard: false,
            variadic: false,
            ty: None,
            default: None,
            deprecated: None,
            notes: Vec::new(),
            span: name.span,
        });
        self.finish_lambda(header, start)
    }

    /// At `=>` after the parameters of a lambda.
    fn finish_lambda(
        &mut self,
        mut header: ProcHeader,
        start: crate::source::Span,
    ) -> PResult<Expr> {
        self.expect(P::FatArrow, "in lambda")?;

        // `(a, b) =>` parses like the unnamed parameter types of a procedure type;
        // a bare identifier there is the parameter's name.
        for p in &mut header.params {
            if p.name.is_none()
                && let Some(Expr {
                    kind: ExprKind::Ident(name, _),
                    span,
                    ..
                }) = p.ty.take_if(|t| matches!(t.kind, ExprKind::Ident(_, _)))
            {
                p.name = Some(crate::ast::Ident {
                    name,
                    span,
                });
            }
        }

        let body = if self.at(P::LBrace) {
            let block = self.parse_proc_body()?;
            let span = block.span;

            mk(ExprKind::Block(Box::new(block)), span)
        } else {
            self.parse_expr()?
        };
        let span = start.to(body.span);

        header.span = span;
        Ok(mk(
            ExprKind::Lambda {
                header: Arc::new(header),
                body: Box::new(body),
            },
            span,
        ))
    }

    // -- parameters ---------------------------------------------------------

    /// Parameters up to and including `close` (the opening token is already consumed).
    pub(super) fn parse_params(&mut self, close: P) -> PResult<Vec<Param>> {
        let saved = std::mem::replace(&mut self.in_list, true);
        let outer = std::mem::replace(&mut self.in_aggregate_body, false);
        let params = self.list(|p| {
            while !p.at(close) {
                p.parse_param_group()?;

                if !p.eat(P::Comma) {
                    break;
                }
            }

            Ok(())
        });

        self.in_list = saved;
        self.in_aggregate_body = outer;
        let params = params?;

        self.expect(close, "to end the parameter list")?;
        Ok(params)
    }

    /// A parameter or declaration type. A bare parenthesized list, as in `f: (*Vector3)`, is a procedure type
    /// returning nothing; parentheses around a type mean nothing here.
    pub(super) fn parse_param_type(&mut self) -> PResult<Expr> {
        if self.at(P::LParen) && !self.paren_starts_header(0) {
            let closes_type = self.matching_paren(0).is_some_and(|close| {
                self.ensure(close + 1 - self.pos);

                matches!(
                    self.toks[close + 1].tok,
                    Tok::Punct(P::Comma | P::Semi | P::RParen | P::Eq)
                )
            });

            if closes_type {
                return self.parse_proc_expr(CallHintFlag::default());
            }
        }

        self.parse_expr()
    }

    /// `a, b: T = v`, `$T: Type`, `using x: *X`, `args: ..Any` or a bare type (procedure types).
    fn parse_param_group(&mut self) -> PResult<()> {
        let start = self.span();
        let (mut using, mut discard, mut using_filter) = (false, false, None);

        loop {
            if self.at_kw("using") && self.using_modifier_follows() {
                self.bump();
                using = true;
                using_filter = Some(self.parse_using_filter()?)
                    .filter(|filter| !matches!(filter, UsingFilter::None));
            } else if self.at_directive("discard") {
                self.bump();
                discard = true;
            } else {
                break;
            }
        }

        if !self.named_param_ahead() {
            let variadic = self.eat(P::DotDot);
            let ty = self.parse_param_type()?;
            let span = start.to(ty.span);

            self.item(Param {
                name: None,
                baked: false,
                auto_bake: false,
                using,
                using_filter,
                discard,
                variadic,
                ty: Some(ty),
                default: None,
                deprecated: None,
                notes: Vec::new(),
                span,
            });

            return Ok(());
        }

        let mut names = Few::new();

        loop {
            // `$$x` bakes only constant arguments (decided per call in sema).
            let baked = matches!(self.tok(), Tok::Punct(P::Dollar));
            let auto = matches!(self.tok(), Tok::Punct(P::DollarDollar));

            if baked || auto {
                self.bump();
            }

            let name = self.ident("as parameter name")?;

            names.push((self.reject_keyword_name(name, false)?, baked, auto));

            if !self.eat(P::Comma) {
                break;
            }
        }

        let (mut variadic, mut ty, mut default) = (false, None, None);

        if self.eat(P::ColonEq) {
            default = Some(self.parse_expr()?);
        } else {
            self.expect(P::Colon, "after the parameter name")?;
            variadic = self.eat(P::DotDot);

            if !matches!(
                self.tok(),
                Tok::Punct(P::Eq | P::Comma | P::Semi | P::RParen)
            ) {
                ty = Some(self.parse_param_type()?);
            }

            if self.eat(P::Eq) {
                default = Some(self.parse_expr()?);
            }
        }

        let mut deprecated = if self.at_directive("deprecated") {
            self.bump();

            Some(match self.tok() {
                Tok::Str(message) => {
                    let message = self.lits.str(*message).clone();

                    self.bump();
                    Some(message)
                }
                _ => None,
            })
        } else {
            None
        };
        let mut notes = self.parse_notes();
        let end = self.prev_span();

        let last = names.len() - 1;

        for (i, &(name, baked, auto_bake)) in names.iter().enumerate() {
            // Each name gets a copy of what the group shares; the last takes the originals.
            let (ty, default, using_filter, deprecated, notes) = if i < last {
                (
                    ty.clone(),
                    default.clone(),
                    using_filter.clone(),
                    deprecated.clone(),
                    notes.clone(),
                )
            } else {
                (
                    ty.take(),
                    default.take(),
                    using_filter.take(),
                    deprecated.take(),
                    std::mem::take(&mut notes),
                )
            };

            self.item(Param {
                name: Some(name),
                baked,
                auto_bake,
                using,
                using_filter,
                discard,
                variadic,
                ty,
                default,
                deprecated,
                notes,
                span: start.to(end),
            });
        }

        Ok(())
    }

    /// At `using` that modifies a parameter, as opposed to a parameter named `using`.
    fn using_modifier_follows(&self) -> bool {
        match self.tok_at(1) {
            Tok::Punct(P::Colon | P::ColonEq) => false,
            Tok::Punct(P::Comma) => self.kw_at(2).is_some_and(is_using_filter),
            _ => true,
        }
    }

    /// At `[$]name {, [$]name} :` or `:=`.
    pub(super) fn named_param_ahead(&mut self) -> bool {
        let mut i = 0;

        loop {
            self.ensure(i + 1);

            if matches!(self.tok_at(i), Tok::Punct(P::Dollar | P::DollarDollar)) {
                i += 1;
            }

            let Tok::Ident(word) = self.tok_at(i) else {
                return false;
            };
            let builtin = super::is_builtin_type_name(word.as_str());

            i += 1;
            self.ensure(i);

            if !matches!(self.tok_at(i), Tok::Punct(P::Comma)) {
                return matches!(self.tok_at(i), Tok::Punct(P::Colon | P::ColonEq));
            }

            // `string,` between names is a nameless parameter of that type, not a name.
            if builtin {
                return false;
            }

            i += 1;
        }
    }

    // -- return values ------------------------------------------------------

    /// After `->`: `int`, `int, bool #must`, `(x: int, y: float)`.
    fn parse_returns(&mut self) -> PResult<Vec<Return>> {
        if self.at(P::LParen) && self.return_list_in_parens() {
            self.bump();
            let returns = self.list(|p| {
                while !p.at(P::RParen) {
                    let value = p.parse_return_value()?;

                    p.item(value);

                    if !(p.eat(P::Comma) || p.eat(P::Semi)) {
                        break;
                    }
                }

                Ok(())
            })?;

            self.expect(P::RParen, "to end the return list")?;

            return Ok(returns);
        }

        self.list(|p| {
            let value = p.parse_return_value()?;

            p.item(value);

            // Inside argument and parameter lists a comma separates the arguments instead.
            while p.at(P::Comma) && (!p.in_list || p.return_list_precedes_body()) {
                p.bump();

                let value = p.parse_return_value()?;

                p.item(value);
            }

            Ok(())
        })
    }

    /// At a `,` inside an argument or field list: whether the tokens up to the next
    /// list separator end at a `{`, which makes them another return type of a
    /// procedure literal whose body follows.
    fn return_list_precedes_body(&mut self) -> bool {
        let mut depth = 0usize;
        let mut at = self.pos + 1;

        while self.reach(at) {
            crate::work::visit(1);

            let token = &self.toks[at];

            self.mark_read(at);
            at += 1;

            match &token.tok {
                Tok::Punct(P::LParen | P::LBracket) => depth += 1,
                Tok::Punct(P::RParen | P::RBracket) if depth > 0 => depth -= 1,
                Tok::Punct(P::LBrace) if depth == 0 => return true,
                Tok::Punct(P::Comma | P::Semi | P::RParen | P::RBrace | P::RBracket) | Tok::Eof
                    if depth == 0 =>
                {
                    return false;
                }
                _ => {}
            }
        }

        false
    }

    /// A parenthesized return list, unless the parentheses are a procedure type's parameters.
    fn return_list_in_parens(&mut self) -> bool {
        let Some(close) = self.matching_paren(0) else {
            return false;
        };

        self.ensure(close + 1 - self.pos);

        !matches!(
            self.toks[(close + 1).min(self.toks.len() - 1)].tok,
            Tok::Punct(P::Arrow)
        )
    }

    fn parse_return_value(&mut self) -> PResult<Return> {
        let start = self.span();
        let name = if matches!(self.tok(), Tok::Ident(_))
            && matches!(self.tok_at(1), Tok::Punct(P::Colon | P::ColonEq))
        {
            let name = self.ident("as return name")?;
            Some(self.reject_keyword_name(name, false)?)
        } else {
            None
        };
        // `y := v`, or the same written `y: = v`.
        let inferred = name.is_some()
            && (self.eat(P::ColonEq)
                || (self.at(P::Colon) && matches!(self.tok_at(1), Tok::Punct(P::Eq)) && {
                    self.bump();
                    self.bump();
                    true
                }));
        let (ty, default) = if inferred {
            (None, Some(self.parse_expr()?))
        } else {
            if name.is_some() {
                self.bump();
            }

            let ty = self.parse_expr()?;

            (
                Some(ty),
                // Only named results take defaults; `(K) -> bool = null` in a
                // parameter list is the parameter's default instead.
                if name.is_some() && self.eat(P::Eq) {
                    Some(self.parse_expr()?)
                } else {
                    None
                },
            )
        };
        let must = self.at_directive("must");

        if must {
            self.bump();
        }

        Ok(Return {
            name,
            ty,
            default,
            must,
            span: start.to(self.prev_span()),
        })
    }

    /// The braces of a procedure body.
    pub(super) fn parse_proc_body(&mut self) -> PResult<crate::ast::Block> {
        let outer = std::mem::replace(&mut self.code_in_args, false);
        let block = self.parse_block();

        self.code_in_args = outer;
        block
    }

    /// `#modify { ... }` or the expression form `#modify check(T)`.
    pub(super) fn parse_modify_body(&mut self) -> PResult<crate::ast::Block> {
        if self.at(P::LBrace) {
            return self.parse_block();
        }

        let expr = self.parse_expr()?;
        let span = expr.span;
        let statement = super::stmt::stmt(crate::ast::StmtKind::Expr(expr), span);

        Ok(crate::ast::Block {
            stmts: vec![statement],
            span,
            checks_off: crate::ast::CheckBits::NONE,
        })
    }

    // -- flags --------------------------------------------------------------

    fn parse_proc_flags(&mut self, header: &mut ProcHeader) -> PResult<()> {
        loop {
            match self.tok() {
                Tok::Ident(name) => match name.as_str() {
                    "inline" => header.flags.inline = CallHintFlag::Inline,
                    "no_inline" => header.flags.inline = CallHintFlag::NoInline,
                    _ => return Ok(()),
                },
                Tok::Directive(name) => {
                    let Some(flag) = ProcFlag::from_name(name.as_str()) else {
                        return Ok(());
                    };

                    self.apply_proc_flag(header, flag)?;

                    continue;
                }
                _ => return Ok(()),
            }

            self.bump();
        }
    }

    /// Consumes the procedure flag directive at the cursor, with any operand it takes.
    fn apply_proc_flag(&mut self, header: &mut ProcHeader, flag: ProcFlag) -> PResult<()> {
        let span = self.bump();
        let flags = &mut header.flags;

        match flag {
            ProcFlag::CCall => flags.set(ProcBits::C_CALL),
            ProcFlag::NoContext => flags.set(ProcBits::NO_CONTEXT),
            ProcFlag::Expand => flags.set(ProcBits::EXPAND),
            ProcFlag::Symmetric => flags.set(ProcBits::SYMMETRIC),
            ProcFlag::CppMethod => flags.set(ProcBits::CPP_METHOD),
            ProcFlag::CppReturnTypeIsNonPod => flags.set(ProcBits::CPP_RETURN_TYPE_IS_NON_POD),
            ProcFlag::RuntimeSupport => flags.set(ProcBits::RUNTIME_SUPPORT),
            ProcFlag::NoDebug => flags.set(ProcBits::NO_DEBUG),
            ProcFlag::NoAbc => flags.set(ProcBits::NO_ABC),
            ProcFlag::NoAoc => flags.set(ProcBits::NO_AOC),
            ProcFlag::NoCall => flags.set(ProcBits::NO_CALL),
            ProcFlag::TypeInfoNone => flags.set(ProcBits::TYPE_INFO_NONE),
            ProcFlag::Intrinsic | ProcFlag::Compiler => {
                if flag == ProcFlag::Intrinsic {
                    flags.set(ProcBits::INTRINSIC);
                } else {
                    flags.set(ProcBits::COMPILER);
                }

                if let Tok::Str(s) = *self.tok() {
                    flags.builtin_name = Some(
                        String::from_utf8_lossy(self.lits.str(s))
                            .into_owned()
                            .into(),
                    );
                    self.bump();
                }
            }
            ProcFlag::TargetFeatures => {
                if let Tok::Str(s) = *self.tok() {
                    flags.target_features = Some(
                        String::from_utf8_lossy(self.lits.str(s))
                            .into_owned()
                            .into(),
                    );
                    self.bump();
                    self.note_lenient(
                        crate::diagnostics::Code::TargetFeatures,
                        span.to(self.prev_span()),
                    );
                }
            }
            ProcFlag::Deprecated | ProcFlag::ProgramExport => {
                let text = match self.tok() {
                    Tok::Str(s) => {
                        let s = self.lits.str(*s).clone();

                        self.bump();
                        Some(s)
                    }
                    _ => None,
                };

                if flag == ProcFlag::Deprecated {
                    flags.deprecated = Some(text);
                } else {
                    flags.program_export = Some(text);
                }
            }
            ProcFlag::Elsewhere => {
                let foreign = self.parse_elsewhere_library()?;

                flags.elsewhere = Some(foreign.as_ref().and_then(|foreign| foreign.library));
                header.foreign = header.foreign.take().or(foreign);
            }
            ProcFlag::Foreign => {
                let library = if matches!(self.tok(), Tok::Ident(_)) {
                    Some(self.ident("after `#foreign`")?)
                } else {
                    None
                };
                let name = self.parse_foreign_symbol();

                header.foreign = Some(Foreign {
                    library,
                    name,
                });
            }
            ProcFlag::Modify => header.modify.push(self.parse_modify_body()?),
            // `#dump` is followed by the body; nothing else to consume.
            ProcFlag::Dump | ProcFlag::EntryPoint | ProcFlag::NoAlias | ProcFlag::CompileTime => {
                flags.other.push(crate::ast::Ident {
                    name: crate::intern::Sym::intern(flag.name()),
                    span,
                });
            }
        }

        Ok(())
    }
}
