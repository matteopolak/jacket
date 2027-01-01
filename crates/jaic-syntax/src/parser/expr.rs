//! Expressions: precedence climbing, prefix/postfix operators and primaries.
use super::{PResult, Parser};
use crate::ast::{
    Arg, BinOp, CallHint, CallHintFlag, CastFlags, Expr, ExprKind, Ident, Parens, UnOp,
};
use crate::diagnostics::Code;
use crate::intern::Sym;
use crate::lexer::{P, Tok};
use crate::lexicon::is_cast_flag;
use crate::source::Span;

pub(super) fn mk(kind: ExprKind, span: Span) -> Expr {
    Expr::new(kind, span)
}

/// Binary operator precedence, lowest first; every level is left associative.
///
/// This is Jai's table, not C's: the bitwise and shift operators share one level that binds
/// tighter than `*` (`1 << 2 + 3` is 7, `1 | 2 & 4` is 0), and `%` sits between `*`/`/`
/// and `+`/`-` (`10 % 3 * 2` is 4, `n - i % n` takes the remainder first). Prefix operators
/// bind tighter still; a prefix `cast`/`xx` sits at `CAST_PREC`. Each relation is
/// documented in docs/spec/expressions/operators.md.
fn binary_op(p: P) -> Option<(u8, BinOp)> {
    Some(match p {
        P::OrOr => (1, BinOp::Or),
        P::AndAnd => (2, BinOp::And),
        P::EqEq => (3, BinOp::Eq),
        P::Ne => (3, BinOp::Ne),
        P::Lt => (4, BinOp::Lt),
        P::Le => (4, BinOp::Le),
        P::Gt => (4, BinOp::Gt),
        P::Ge => (4, BinOp::Ge),
        P::Plus => (5, BinOp::Add),
        P::Minus => (5, BinOp::Sub),
        P::Percent => (6, BinOp::Rem),
        P::Star => (7, BinOp::Mul),
        P::Slash => (7, BinOp::Div),
        P::Amp => (BITWISE_PREC, BinOp::BitAnd),
        P::Pipe => (BITWISE_PREC, BinOp::BitOr),
        P::Caret => (BITWISE_PREC, BinOp::BitXor),
        P::Shl => (BITWISE_PREC, BinOp::Shl),
        P::Shr => (BITWISE_PREC, BinOp::Shr),
        P::Rotl => (BITWISE_PREC, BinOp::Rotl),
        P::Rotr => (BITWISE_PREC, BinOp::Rotr),
        _ => return None,
    })
}

/// The level of a prefix `cast(T)` / `xx`: its value takes the operators that bind tighter
/// (the bitwise and shift level), and the cast's result is the operand of everything looser.
const CAST_PREC: u8 = 8;

const BITWISE_PREC: u8 = CAST_PREC + 1;

impl Parser<'_> {
    pub(super) fn parse_expr(&mut self) -> PResult<Expr> {
        self.parse_binary(0)
    }

    /// Precedence climbing: an operand followed by the operators that bind tighter than
    /// `min_prec`.
    fn parse_binary(&mut self, min_prec: u8) -> PResult<Expr> {
        let lhs = self.parse_unary()?;
        self.parse_binary_after(lhs, min_prec)
    }

    /// Continues `parse_binary` after its first operand.
    pub(super) fn parse_binary_after(&mut self, lhs: Expr, min_prec: u8) -> PResult<Expr> {
        let entry = self.depth;
        let parsed = self.binary_chain(lhs, min_prec);

        self.depth = entry;
        parsed
    }

    /// The operators of one precedence level apply left to right, so each one makes the tree a
    /// level deeper; it counts toward `MAX_NESTING` like a bracket does.
    fn binary_chain(&mut self, mut lhs: Expr, min_prec: u8) -> PResult<Expr> {
        while let Some((prec, op)) = self.peek_binary_op() {
            if prec <= min_prec {
                break;
            }

            self.deepen()?;
            self.bump();
            let op = self.shift_modifier(op);
            let rhs = self.parse_binary(prec)?;
            let span = lhs.span.to(rhs.span);

            lhs = mk(ExprKind::Binary(op, Box::new(lhs), Box::new(rhs)), span);
        }

        Ok(lhs)
    }

    /// The value of a prefix `cast(T)` or `xx`: a unary operand plus any bitwise and shift
    /// operators after it (`cast(float) (x >> 16) & 0xFF` casts the masked integer), but
    /// not `*`, `+`, comparisons or logical operators, which apply to the cast's result
    /// (`cast(s64) p - cast(s64) q` subtracts two integers).
    fn parse_cast_value(&mut self) -> PResult<Expr> {
        let first = self.parse_unary()?;
        self.parse_binary_after(first, CAST_PREC)
    }

    /// `,logical` after `>>` or `>>=`, and `,small` after a shift whose count is known to be less
    /// than the width of the value. No operand can start with a comma, so it is unambiguous.
    /// `,small` allows code that leaves the count unchecked; a shift means the same without it.
    pub(super) fn shift_modifier(&mut self, op: BinOp) -> BinOp {
        if matches!(op, BinOp::Shl | BinOp::Shr)
            && self.at(P::Comma)
            && self.kw_at(1) == Some("small")
        {
            self.bump();
            self.bump();

            return op;
        }

        if op == BinOp::Shr && self.at(P::Comma) && self.kw_at(1) == Some("logical") {
            self.bump();
            self.bump();

            return BinOp::ShrLogical;
        }

        op
    }

    fn peek_binary_op(&self) -> Option<(u8, BinOp)> {
        let Tok::Punct(p) = self.tok() else {
            return None;
        };

        // `if x == {` opens a switch rather than continuing the expression.
        if *p == P::EqEq && self.switch_body_follows(1) {
            return None;
        }

        // After `}` on the previous line, `*p = 1;` and `-x;` start new statements.
        if self.continues_after_block() && matches!(p, P::Star | P::Minus | P::Plus | P::Shl) {
            return None;
        }

        if self.recovery.is_some() && self.continues_after_block() {
            return None;
        }

        binary_op(*p)
    }

    /// True at `{` or `#complete {` starting at offset `n`.
    pub(super) fn switch_body_follows(&self, n: usize) -> bool {
        self.at_n(n, P::LBrace)
            || (self.directive_at(n) == Some("complete") && self.at_n(n + 1, P::LBrace))
    }

    /// A line starting right after a `}` begins a new statement, not an operator continuation.
    fn continues_after_block(&self) -> bool {
        self.newline_before() && self.pos > 0 && self.at_prev(P::RBrace)
    }

    pub(super) fn at_prev(&self, p: P) -> bool {
        self.pos > 0 && matches!(&self.toks[self.pos - 1].tok, Tok::Punct(q) if *q == p)
    }

    // -- unary ------------------------------------------------------------

    pub(super) fn parse_unary(&mut self) -> PResult<Expr> {
        self.nested(Self::parse_unary_inner)
    }

    fn parse_unary_inner(&mut self) -> PResult<Expr> {
        let start = self.span();
        let shl = matches!(self.tok(), Tok::Punct(P::Shl));
        let op = match self.tok() {
            Tok::Punct(P::Minus) => UnOp::Neg,
            Tok::Punct(P::Plus) => UnOp::Plus,
            Tok::Punct(P::Bang) => UnOp::Not,
            Tok::Punct(P::Tilde) => UnOp::BitNot,
            Tok::Punct(P::Star) => UnOp::Star,
            Tok::Punct(P::Shl) => UnOp::Deref,
            Tok::Punct(P::Backtick) => return self.parse_backtick(),
            Tok::Punct(P::LParen) if self.at_n(1, P::DotStar) && self.at_n(2, P::RParen) => {
                // `(.*) value` is a prefix dereference.
                self.bump();
                self.bump();
                UnOp::Deref
            }
            Tok::Ident(name) => match name.as_str() {
                "cast" => return self.parse_cast(),
                "xx" if self.xx_is_cast() => return self.parse_xx(),
                "inline" | "no_inline" => return self.parse_inline(),
                _ => return self.parse_postfix(true),
            },
            _ => return self.parse_postfix(true),
        };

        self.bump();
        let operand = self.parse_unary()?;
        let span = start.to(operand.span);

        if shl {
            self.note_deprecated(crate::diagnostics::Code::PrefixDereference, span);
        }

        // `*Block.[a, b]` is an array literal of `*Block`; `*(Block.[a, b])` takes the address of
        // an array literal.
        if op == UnOp::Star
            && !operand.parenthesized()
            && matches!(
                &operand.kind,
                ExprKind::ArrayLit {
                    ty: Some(_),
                    ..
                }
            )
            && let ExprKind::ArrayLit {
                ty: Some(elem),
                elems,
            } = operand.kind
        {
            let elem_span = start.to(elem.span);
            let pointer = mk(ExprKind::Unary(UnOp::Star, elem), elem_span);

            return Ok(mk(
                ExprKind::ArrayLit {
                    ty: Some(Box::new(pointer)),
                    elems,
                },
                span,
            ));
        }

        Ok(mk(ExprKind::Unary(op, Box::new(operand)), span))
    }

    fn parse_backtick(&mut self) -> PResult<Expr> {
        let start = self.bump();
        let inner = self.parse_primary()?;
        let span = start.to(inner.span);

        self.note_deprecated(crate::diagnostics::Code::DeprecatedBacktick, span);

        let expr = mk(ExprKind::Backtick(Box::new(inner)), span);

        self.postfix_loop(expr, true)
    }

    fn parse_cast(&mut self) -> PResult<Expr> {
        let start = self.bump();
        let flags = self.parse_cast_flags()?;

        self.expect(P::LParen, "after `cast`")?;
        let ty = self.parse_expr()?;

        // Newer syntax: `cast(T, value)`.
        if self.eat(P::Comma) {
            let value = self.parse_expr()?;
            let end = self.expect(P::RParen, "after the value in `cast`")?;
            let span = start.to(end);
            let cast = mk(
                ExprKind::Cast {
                    ty: Some(Box::new(ty)),
                    value: Box::new(value),
                    flags,
                    form: crate::ast::CastForm::Call,
                },
                span,
            );

            return self.postfix_loop(cast, true);
        }

        self.expect(P::RParen, "after the type in `cast`")?;
        let value = self.parse_cast_value()?;
        let span = start.to(value.span);

        Ok(mk(
            ExprKind::Cast {
                ty: Some(Box::new(ty)),
                value: Box::new(value),
                flags,
                form: crate::ast::CastForm::Prefix,
            },
            span,
        ))
    }

    /// `xx` is the auto-cast operator unless it is used as a plain name (`xx, y`).
    fn xx_is_cast(&self) -> bool {
        !matches!(
            self.tok_at(1),
            Tok::Punct(
                P::Comma | P::Semi | P::RParen | P::Eq | P::Colon | P::ColonEq | P::ColonColon
            )
        ) || self.kw_at(2).is_some_and(is_cast_flag)
    }

    fn parse_xx(&mut self) -> PResult<Expr> {
        let start = self.bump();
        let flags = self.parse_cast_flags()?;
        let value = self.parse_cast_value()?;
        let span = start.to(value.span);

        Ok(mk(
            ExprKind::Cast {
                ty: None,
                value: Box::new(value),
                flags,
                form: crate::ast::CastForm::Prefix,
            },
            span,
        ))
    }

    /// The modifiers after `cast` or `xx` (`,no_check`, `,force`, `,trunc`). Naming one twice is an error.
    fn parse_cast_flags(&mut self) -> PResult<CastFlags> {
        let mut flags = CastFlags::default();

        while self.at(P::Comma) && self.kw_at(1).is_some_and(is_cast_flag) {
            self.bump();
            self.set_cast_flag(&mut flags)?;
        }

        Ok(flags)
    }

    /// Reads one cast modifier into `flags`.
    fn set_cast_flag(&mut self, flags: &mut CastFlags) -> PResult<()> {
        let slot = match self.kw() {
            Some("no_check") => &mut flags.no_check,
            Some("force") => &mut flags.force,
            Some("trunc" | "truncate") => &mut flags.truncate,
            _ => {
                return Err(self.expected(
                    "a cast modifier (`no_check`, `trunc` or `force`)",
                    "after the type",
                ));
            }
        };

        if std::mem::replace(slot, true) {
            return Err(self.error(
                Code::ParseExpectedToken,
                "this cast modifier is already set",
            ));
        }

        self.bump();
        Ok(())
    }

    /// `inline f(x)` / `no_inline f(x)` call hints, and `inline (a: int) {..}` procedure flags.
    fn parse_inline(&mut self) -> PResult<Expr> {
        let hint = if self.at_kw("inline") {
            CallHint::Inline
        } else {
            CallHint::NoInline
        };

        if self.at_n(1, P::LParen) && self.paren_starts_header(1) || self.at_n(1, P::Arrow) {
            self.bump();
            let flag = if hint == CallHint::Inline {
                CallHintFlag::Inline
            } else {
                CallHintFlag::NoInline
            };
            let proc = self.parse_proc_expr(flag)?;

            return self.postfix_loop(proc, true);
        }

        let start = self.bump();
        let mut operand = self.parse_unary()?;

        if is_plain_value(&operand) {
            let word = if hint == CallHint::Inline {
                "inline"
            } else {
                "no_inline"
            };

            return Err(crate::diagnostics::Diagnostic::new(
                Code::ParseExpectedToken,
                start.to(operand.span),
                format!("expected a call after `{word}`"),
            )
            .with_help(format!("write `{word} f(x)`, or remove `{word}`")));
        }

        if let ExprKind::Call {
            hint: slot, ..
        } = &mut operand.kind
        {
            *slot = hint;
        }

        operand.span = start.to(operand.span);
        Ok(operand)
    }

    // -- postfix ----------------------------------------------------------

    /// Primary expression followed by member access, calls, indexing and literals.
    /// With `literals == false`, `.{` / `.[` are not consumed (array element types).
    pub(super) fn parse_postfix(&mut self, literals: bool) -> PResult<Expr> {
        let primary = self.parse_primary()?;
        self.postfix_loop(primary, literals)
    }

    pub(super) fn postfix_loop(&mut self, expr: Expr, literals: bool) -> PResult<Expr> {
        let entry = self.depth;
        let parsed = self.postfix_chain(expr, literals);

        self.depth = entry;
        parsed
    }

    /// Each member access, index or call wraps the expression so far, so it counts toward
    /// `MAX_NESTING` like a bracket does.
    fn postfix_chain(&mut self, mut expr: Expr, literals: bool) -> PResult<Expr> {
        loop {
            self.deepen()?;

            let start = expr.span;

            match self.tok() {
                Tok::Punct(P::Dot | P::DotStar) if self.continues_after_block() => return Ok(expr),
                Tok::Punct(P::Dot) if self.at_n(1, P::LParen) => {
                    // `value.(T)` is `cast(T) value`.
                    self.bump();
                    self.bump();
                    let ty = self.parse_expr()?;
                    // `value.(u32, trunc)`: cast flags after the type.
                    let mut flags = CastFlags::default();

                    while self.eat(P::Comma) {
                        self.set_cast_flag(&mut flags)?;
                    }

                    let end = self.expect(P::RParen, "after the type in `.(T)`")?;
                    let kind = ExprKind::Cast {
                        ty: Some(Box::new(ty)),
                        value: Box::new(expr),
                        flags,
                        form: crate::ast::CastForm::Postfix,
                    };

                    expr = mk(kind, start.to(end));
                }
                Tok::Punct(P::Dot) => {
                    self.bump();
                    let member = if self.operator_name_follows() {
                        self.parse_operator_name()?
                    } else if let Tok::Str(text) = *self.tok() {
                        // `a.b."c"`: a member named by a string literal.
                        let name = Sym::intern(&String::from_utf8_lossy(self.lits.str(text)));
                        let span = self.bump();

                        Ident {
                            name,
                            span,
                        }
                    } else {
                        self.ident("after `.`")?
                    };

                    expr = mk(
                        ExprKind::Member(Box::new(expr), member),
                        start.to(member.span),
                    );
                }
                Tok::Punct(P::DotStar) => {
                    let end = self.bump();

                    expr = mk(ExprKind::Unary(UnOp::Deref, Box::new(expr)), start.to(end));
                }
                Tok::Punct(P::DotBrace) if literals => {
                    self.bump();
                    let fields = self.parse_args(P::RBrace, "in struct literal")?;
                    let end = self.prev_span();

                    expr = mk(
                        ExprKind::StructLit {
                            ty: Some(Box::new(expr)),
                            fields: fields.into(),
                        },
                        start.to(end),
                    );
                }
                Tok::Punct(P::DotBracket) if literals => {
                    self.bump();
                    let elems = self.parse_elements(P::RBracket, "in array literal")?;
                    let end = self.prev_span();

                    expr = mk(
                        ExprKind::ArrayLit {
                            ty: Some(Box::new(expr)),
                            elems: elems.into(),
                        },
                        start.to(end),
                    );
                }
                Tok::Punct(P::LBracket)
                    if !self.continues_after_block()
                        && (!self.in_asm_size || self.span().start == self.prev_span().end) =>
                {
                    self.bump();
                    let index = self.parse_expr()?;
                    let end = self.expect(P::RBracket, "after index expression")?;

                    expr = mk(
                        ExprKind::Index(Box::new(expr), Box::new(index)),
                        start.to(end),
                    );
                }
                // `(.*)` after an expression starts a prefix dereference, not an argument list:
                // `if (found) (.*)out = value;`.
                Tok::Punct(P::LParen)
                    if !self.continues_after_block()
                        && (!self.at_n(1, P::DotStar) || !self.at_n(2, P::RParen)) =>
                {
                    let open = self.toks[self.pos].span.start;

                    if self.ide_call_opens.contains(&open) {
                        self.ide_call_callees.insert(open, expr.clone());
                    }

                    self.bump();
                    let args = self.parse_args(P::RParen, "in argument list")?;
                    let end = self.prev_span();

                    expr = mk(
                        ExprKind::Call {
                            callee: Box::new(expr),
                            args: args.into(),
                            hint: CallHint::None,
                        },
                        start.to(end),
                    );
                }
                _ => return Ok(expr),
            }
        }
    }

    /// Comma-separated call arguments / literal fields up to and including `close`.
    pub(super) fn parse_args(&mut self, close: P, context: &str) -> PResult<Vec<Arg>> {
        let saved = std::mem::replace(&mut self.in_list, true);
        // `f(,, allocator = temp)`: context arguments with no ordinary arguments before them.
        let mut after_context_comma = self.at(P::Comma) && self.at_n(1, P::Comma);

        if after_context_comma {
            self.bump();
            self.bump();
        }

        let args = self.list(|p| {
            while !p.at(close) {
                let mut arg = p.parse_arg()?;

                arg.context = after_context_comma;
                p.item(arg);

                if !p.eat(P::Comma) {
                    break;
                }

                // `f(a, b,, allocator = temp)`: everything after `,,` modifies the context. A
                // trailing comma may come first: `f(a, b, ,, allocator = temp)`.
                if !after_context_comma && p.at(P::Comma) && p.at_n(1, P::Comma) {
                    p.bump();
                }

                after_context_comma |= p.eat(P::Comma);
            }

            Ok(())
        })?;

        self.in_list = saved;
        self.expect(close, context)?;
        Ok(args)
    }

    pub(super) fn parse_arg(&mut self) -> PResult<Arg> {
        let mut spread = self.eat(P::DotDot);
        let (mut name, mut target) = (None, None);

        if !spread && let Some(simple) = self.named_arg_ahead() {
            if simple {
                name = Some(self.ident("as argument name")?);
            } else {
                target = Some(Box::new(self.parse_postfix(true)?));
            }

            self.bump();
            spread = self.eat(P::DotDot);
        }

        let value = self.parse_expr()?;

        Ok(Arg {
            name,
            target,
            context: false,
            spread,
            value,
        })
    }

    /// At `name =` (`Some(true)`) or `a.b[i] =` (`Some(false)`).
    fn named_arg_ahead(&mut self) -> Option<bool> {
        if !matches!(self.tok_at(0), Tok::Ident(_)) {
            return None;
        }

        let mut i = 1;

        loop {
            self.ensure(i + 1);

            match (self.tok_at(i), self.tok_at(i + 1)) {
                (Tok::Punct(P::Dot), Tok::Ident(_)) => i += 2,
                (Tok::Punct(P::LBracket), _) => i = self.bracket_end(i)?,
                (Tok::Punct(P::Eq), _) => return Some(i == 1),
                _ => return None,
            }
        }
    }

    /// Offset just past the `]` matching the `[` at offset `n`.
    pub(super) fn bracket_end(&mut self, n: usize) -> Option<usize> {
        let mut depth = 0usize;

        for i in n.. {
            self.ensure(i);

            match self.tok_at(i) {
                Tok::Punct(P::LBracket | P::DotBracket) => depth += 1,
                Tok::Punct(P::RBracket) => {
                    depth -= 1;

                    if depth == 0 {
                        return Some(i + 1);
                    }
                }
                Tok::Eof => return None,
                _ => {}
            }
        }

        None
    }

    /// Comma-separated plain expressions up to and including `close`.
    pub(super) fn parse_elements(&mut self, close: P, context: &str) -> PResult<Vec<Expr>> {
        let saved = std::mem::replace(&mut self.in_list, true);
        let elems = self.list(|p| {
            while !p.at(close) {
                let element = p.parse_expr()?;

                p.item(element);

                if !p.eat(P::Comma) {
                    break;
                }
            }

            Ok(())
        })?;

        self.in_list = saved;
        self.expect(close, context)?;
        Ok(elems)
    }

    // -- primary ----------------------------------------------------------

    pub(super) fn parse_primary(&mut self) -> PResult<Expr> {
        let span = self.span();

        match *self.tok() {
            Tok::Int(v) => {
                self.bump();
                let text = self.literal_text(span);

                Ok(mk(
                    ExprKind::int_literal(self.lits.int(v).get(), text),
                    span,
                ))
            }
            Tok::Float(v) => {
                self.bump();

                if self.is_exponent_without_fraction(span) {
                    self.note_lenient(crate::diagnostics::Code::FloatExponent, span);
                }

                let text = self.literal_text(span);
                Ok(mk(ExprKind::float_literal(self.lits.float(v), text), span))
            }
            Tok::Str(s) => {
                self.bump();
                Ok(mk(ExprKind::Str(self.lits.str(s).clone()), span))
            }
            Tok::Ident(name) => self.parse_ident_primary(name),
            Tok::Directive(name) => self.parse_directive_expr(name.as_str()),
            Tok::Punct(p) => self.parse_punct_primary(p),
            Tok::Note(_) | Tok::Constant(_) | Tok::LayoutCheck | Tok::Eof => {
                Err(self.expected("expression", ""))
            }
        }
    }

    /// The source text of the literal token at `span`; empty when the parser has no source.
    fn literal_text(&self, span: Span) -> &str {
        self.src
            .get(span.start as usize..span.end as usize)
            .unwrap_or("")
    }

    /// Whether the float literal at `span` is decimal, has an exponent and no `.`: `1e20`.
    fn is_exponent_without_fraction(&self, span: Span) -> bool {
        let text = self.literal_text(span);
        let hex = ["0x", "0X", "0h", "0H"]
            .iter()
            .any(|prefix| text.starts_with(prefix));

        !hex && !text.contains('.') && text.contains(['e', 'E'])
    }

    fn parse_ident_primary(&mut self, name: Sym) -> PResult<Expr> {
        let span = self.span();

        match name.as_str() {
            "true" | "false" => {
                self.bump();
                Ok(mk(ExprKind::Bool(name.as_str() == "true"), span))
            }
            "null" => {
                self.bump();
                Ok(mk(ExprKind::Null, span))
            }
            "context" => {
                self.bump();
                Ok(mk(ExprKind::Context, span))
            }
            "struct" | "union" => self.parse_struct_expr(),
            "enum" | "enum_flags" => self.parse_enum_expr(),
            "ifx" => self.parse_ifx(false),
            "operator" if self.operator_name_follows() => {
                let name = self.parse_operator_name()?;

                Ok(mk(ExprKind::Ident(name.name), name.span))
            }
            _ if self.at_n(1, P::FatArrow) => self.parse_lambda(),
            _ => {
                self.bump();
                Ok(mk(ExprKind::Ident(name), span))
            }
        }
    }

    fn parse_punct_primary(&mut self, p: P) -> PResult<Expr> {
        let span = self.span();

        match p {
            P::LParen if self.paren_starts_header(0) => {
                self.parse_proc_expr(CallHintFlag::default())
            }
            P::Arrow => self.parse_proc_expr(CallHintFlag::default()),
            P::LParen => {
                self.bump();
                let inner = self.parse_value_expr()?;
                let close = self.expect(P::RParen, "to close the parenthesized expression")?;

                Ok(Expr {
                    parens: Some(Parens::new(span, close, inner.span)),
                    ..inner
                })
            }
            P::LBracket if self.bracket_is_literal() => {
                self.bump();
                let elems = self.parse_elements(P::RBracket, "in array literal")?;

                Ok(mk(
                    ExprKind::ArrayLit {
                        ty: None,
                        elems: elems.into(),
                    },
                    span.to(self.prev_span()),
                ))
            }
            P::LBracket => self.parse_array_type(),
            P::DotBrace => {
                self.bump();
                let fields = self.parse_args(P::RBrace, "in struct literal")?;

                Ok(mk(
                    ExprKind::StructLit {
                        ty: None,
                        fields: fields.into(),
                    },
                    span.to(self.prev_span()),
                ))
            }
            P::DotBracket => {
                self.bump();
                let elems = self.parse_elements(P::RBracket, "in array literal")?;

                Ok(mk(
                    ExprKind::ArrayLit {
                        ty: None,
                        elems: elems.into(),
                    },
                    span.to(self.prev_span()),
                ))
            }
            P::Dot => {
                self.bump();
                let member = self.ident("after `.`")?;
                Ok(mk(ExprKind::InferredMember(member), span.to(member.span)))
            }
            P::LBrace if self.brace_is_struct_literal() => {
                self.bump();
                let fields = self.parse_args(P::RBrace, "in struct literal")?;

                Ok(mk(
                    ExprKind::StructLit {
                        ty: None,
                        fields: fields.into(),
                    },
                    span.to(self.prev_span()),
                ))
            }
            P::LBrace => {
                // `f({x: 1, y: 2})`: fields named with `:` read as declarations, so as a block.
                let colon_fields = matches!(self.tok_at(1), Tok::Ident(_))
                    && self.at_n(2, P::Colon)
                    && self.brace_separator() == Some(P::Comma);
                let block = self.parse_block().map_err(|mut e| {
                    if colon_fields && e.help.is_empty() {
                        e.help.push(
                            "a struct literal names its fields with `=`, as in `{x = 1, y = 2}`; with `:` the braces hold declarations"
                                .into(),
                        );
                    }

                    e
                })?;
                let span = block.span;

                Ok(mk(ExprKind::Block(Box::new(block)), span))
            }
            P::Uninit => {
                self.bump();
                Ok(mk(ExprKind::Uninit, span))
            }
            P::Dollar | P::DollarDollar => self.parse_poly_var(),
            _ => Err(self.missing_operand()),
        }
    }

    /// At `{` in expression position: `{ a = 1, b = 2 }` and `{1, .A}` are struct literals
    /// written without the dot, a block has `;`s or starts with a statement keyword. A lambda's
    /// body (`x => { ... }`) is always a block.
    fn brace_is_struct_literal(&mut self) -> bool {
        if self.at_n(1, P::RBrace) {
            return true;
        }

        if self.at_prev(P::FatArrow) {
            return false;
        }

        let statement = self
            .kw_at(1)
            .and_then(super::stmt::Keyword::of)
            .is_some_and(super::stmt::Keyword::only_starts_statements)
            || matches!(self.tok_at(1), Tok::Directive(d) if d.as_str() != "char")
            || self.at_n(1, P::Backtick);

        if statement {
            return false;
        }

        // `{ name := ... }` declares; `{ name = 1, ... }` names a field.
        if matches!(self.tok_at(1), Tok::Ident(_))
            && matches!(
                self.tok_at(2),
                Tok::Punct(P::Colon | P::ColonColon | P::ColonEq)
            )
        {
            return false;
        }

        match self.brace_separator() {
            Some(separator) => separator == P::Comma,
            // One statement that ends in a block of its own (`{ if c { ... } }`) has no `;`, but a
            // block can't end in an assignment without one, so `{ name = { ... } }` names a field.
            None => self.brace_names_field() || !self.brace_ends_in_block(),
        }
    }

    /// At `{`: whether the braces open with `name =`.
    fn brace_names_field(&self) -> bool {
        matches!(self.tok_at(1), Tok::Ident(_)) && self.at_n(2, P::Eq)
    }

    /// At `{`: whether the last thing inside the braces is a block (`{ ... }`, not `.{ ... }`).
    fn brace_ends_in_block(&mut self) -> bool {
        let mut openers = Vec::new();
        let mut last_closed = None;

        for i in 0.. {
            self.ensure(i);

            match self.tok_at(i) {
                Tok::Punct(
                    p @ (P::LBrace | P::DotBrace | P::LParen | P::LBracket | P::DotBracket),
                ) => {
                    openers.push(*p);
                    last_closed = None;
                }
                Tok::Punct(P::RBrace | P::RParen | P::RBracket) => {
                    let opener = openers.pop();

                    if openers.is_empty() {
                        return last_closed == Some(P::LBrace);
                    }

                    last_closed = opener;
                }
                Tok::Eof => return false,
                _ => last_closed = None,
            }
        }

        false
    }

    /// At `{`: the first `;` or `,` directly inside the braces, `None` when there is neither.
    /// An unclosed brace counts as holding statements.
    fn brace_separator(&mut self) -> Option<P> {
        let mut depth = 0usize;

        for i in 0.. {
            self.ensure(i);

            match self.tok_at(i) {
                Tok::Punct(P::LBrace | P::DotBrace | P::LParen | P::LBracket | P::DotBracket) => {
                    depth += 1;
                }
                Tok::Punct(P::RBrace | P::RParen | P::RBracket) => {
                    depth -= 1;

                    if depth == 0 {
                        break;
                    }
                }
                Tok::Punct(p @ (P::Semi | P::Comma)) if depth == 1 => return Some(*p),
                Tok::Eof => return Some(P::Semi),
                _ => {}
            }
        }

        None
    }

    /// At `operator` followed by an operator symbol (`Basic.operator-`, `operator==`).
    pub(super) fn operator_name_follows(&self) -> bool {
        self.at_kw("operator")
            && matches!(
                self.tok_at(1),
                Tok::Punct(
                    P::Plus
                        | P::Minus
                        | P::Star
                        | P::Slash
                        | P::Percent
                        | P::EqEq
                        | P::Ne
                        | P::Lt
                        | P::Le
                        | P::Gt
                        | P::Ge
                        | P::Amp
                        | P::Pipe
                        | P::Caret
                        | P::Shl
                        | P::Shr
                        | P::LBracket
                )
            )
    }

    /// Consumes `operator` and its symbol(s) as one identifier named e.g. `operator[]=` or
    /// `operator*[]`, spelled as the declaration `operator *[] :: ...` names it.
    pub(super) fn parse_operator_name(&mut self) -> PResult<Ident> {
        let start = self.bump();
        let mut text = String::from("operator");

        if let Tok::Punct(mut symbol) = *self.tok() {
            text.push_str(symbol.text());
            self.bump();

            if symbol == P::Star && self.at(P::LBracket) && self.at_n(1, P::RBracket) {
                symbol = P::LBracket;
                text.push('[');
                self.bump();
            }

            if symbol == P::LBracket {
                self.expect(P::RBracket, "in operator name")?;
                text.push(']');

                if self.eat(P::Eq) {
                    text.push('=');
                }
            }
        }

        Ok(Ident {
            name: Sym::intern(&text),
            span: start.to(self.prev_span()),
        })
    }

    /// Whether the `[` here opens an array literal (`[1, 2]`, `[]`) rather than an array type
    /// (`[4] int`, `[] int`, `[..] int`).
    ///
    /// Both are bracket groups at the start of an expression, so the tokens after the matching `]`
    /// decide: an array type is always followed by its element type, which starts with a name,
    /// a directive (`#run`), `*`, `[`, `(`, `$` or `..`, while nothing that can follow a literal starts that way
    /// (`;`, `,`, `)`, `}`, an operator, `then`, `else`, ...). `[..]` is always a type, and so is a group where an array size starts (`[[N] T] U` is not a size). A literal
    /// followed by another bracket group, as in `[1, 2][0]`, is a literal only when it holds a comma.
    fn bracket_is_literal(&mut self) -> bool {
        if self.pos == self.array_size_at || (self.at_n(1, P::DotDot) && self.at_n(2, P::RBracket))
        {
            return false;
        }

        let Some(end) = self.bracket_end(0) else {
            return self.unclosed_bracket_has_comma();
        };

        self.ensure(end);

        match self.tok_at(end) {
            Tok::Ident(name) => matches!(
                name.as_str(),
                "then" | "else" | "if" | "for" | "while" | "case" | "ifx" | "using"
            ),
            Tok::Directive(_)
            | Tok::Punct(P::Star | P::LParen | P::Dollar | P::DollarDollar | P::DotDot) => false,
            Tok::Punct(P::LBracket) => (1..end - 1).any(|i| self.at_depth_comma(i, end - 1)),
            _ => true,
        }
    }

    /// Whether the unclosed bracket group here has a comma directly inside before the statement
    /// ends. An array type cannot, so it is a literal missing its `]`.
    fn unclosed_bracket_has_comma(&mut self) -> bool {
        let mut depth = 0usize;

        for i in 1.. {
            self.ensure(i);

            match self.tok_at(i) {
                Tok::Punct(P::LBracket | P::DotBracket | P::LParen | P::LBrace | P::DotBrace) => {
                    depth += 1;
                }
                Tok::Punct(P::RBracket | P::RParen | P::RBrace) if depth > 0 => depth -= 1,
                Tok::Punct(P::Comma) if depth == 0 => return true,
                Tok::Punct(P::Semi) if depth == 0 => break,
                Tok::Punct(P::RBracket | P::RParen | P::RBrace) | Tok::Eof => break,
                _ => {}
            }
        }

        false
    }

    /// Whether token `i` is a comma directly inside the bracket group that ends at `last`.
    fn at_depth_comma(&self, i: usize, last: usize) -> bool {
        if !self.at_n(i, P::Comma) {
            return false;
        }

        let mut depth = 0usize;

        for j in 1..i.min(last) {
            match self.tok_at(j) {
                Tok::Punct(P::LBracket | P::DotBracket | P::LParen | P::LBrace | P::DotBrace) => {
                    depth += 1;
                }
                Tok::Punct(P::RBracket | P::RParen | P::RBrace) => depth = depth.saturating_sub(1),
                _ => {}
            }
        }

        depth == 0
    }

    /// `[N] T`, `[] T`, `[..] T`. The element type does not take `.{`/`.[` literals,
    /// so `[2]int.[1, 2]` is an array literal of type `[2]int`.
    fn parse_array_type(&mut self) -> PResult<Expr> {
        use crate::ast::ArraySize;
        let start = self.bump();
        let size = if self.eat(P::RBracket) {
            ArraySize::View
        } else if self.at(P::DotDot) && self.at_n(1, P::RBracket) {
            self.bump();
            self.bump();
            ArraySize::Resizable
        } else {
            self.array_size_at = self.pos;
            let n = self.parse_expr()?;

            self.expect(P::RBracket, "after array size")?;
            ArraySize::Fixed(Box::new(n))
        };
        let elem = self.parse_element_type()?;
        let span = start.to(elem.span);

        Ok(mk(
            ExprKind::ArrayType {
                size,
                elem: Box::new(elem),
            },
            span,
        ))
    }

    fn parse_element_type(&mut self) -> PResult<Expr> {
        self.nested(Self::parse_element_type_inner)
    }

    fn parse_element_type_inner(&mut self) -> PResult<Expr> {
        if self.at(P::Star) {
            let start = self.bump();
            let inner = self.parse_element_type()?;
            let span = start.to(inner.span);

            return Ok(mk(ExprKind::Unary(UnOp::Star, Box::new(inner)), span));
        }

        self.parse_postfix(false)
    }

    /// `$T`, `$$x`, `$T/Interface`, `$T/interface Interface`.
    fn parse_poly_var(&mut self) -> PResult<Expr> {
        let start = self.span();
        let baked = self.at(P::DollarDollar);

        self.bump();
        let name = self.ident("after `$`")?;
        let mut end = name.span;

        if self.at(P::Slash) {
            self.bump();
            let interface = self.at_kw("interface") && matches!(self.tok_at(1), Tok::Ident(_));

            if interface {
                self.bump();
            }

            let restriction = self.parse_postfix(true)?;

            end = restriction.span;
            let kind = ExprKind::PolyRestricted {
                name: name.name,
                restriction: Box::new(restriction),
                interface,
            };

            return Ok(mk(kind, start.to(end)));
        }

        Ok(mk(
            ExprKind::PolyVar {
                name: name.name,
                baked,
            },
            start.to(end),
        ))
    }

    pub(super) fn parse_ifx(&mut self, is_static: bool) -> PResult<Expr> {
        let start = self.bump();
        let cond = self.parse_expr()?;

        self.parse_ifx_after(start, cond, is_static)
    }

    /// `ifx` after its condition.
    pub(super) fn parse_ifx_after(
        &mut self,
        start: Span,
        cond: Expr,
        is_static: bool,
    ) -> PResult<Expr> {
        let ends_here = matches!(
            self.tok(),
            Tok::Punct(P::Semi | P::Comma | P::RParen | P::RBracket | P::RBrace) | Tok::Eof
        );
        let then_value = if self.at_kw("else") || ends_here {
            None
        } else {
            self.eat_kw("then");
            Some(Box::new(self.parse_branch_value()?))
        };

        // `#ifx c then a; else b;`: the `;` before `else` is allowed, as in `if c then a; else b;`.
        if is_static && matches!(self.tok(), Tok::Punct(P::Semi)) && self.kw_at(1) == Some("else") {
            self.bump();
        }

        let else_value = if self.eat_kw("else") {
            Some(Box::new(self.parse_branch_value()?))
        } else {
            None
        };
        let span = start.to(self.prev_span());

        Ok(mk(
            ExprKind::Ifx {
                cond: Box::new(cond),
                then_value,
                else_value,
                is_static,
            },
            span,
        ))
    }

    /// An `ifx` arm: a block, or an expression, which may be a struct literal without its `.`
    /// (`ifx c then T.{1} else {2}`). `{}` stays an empty block.
    pub(super) fn parse_branch_value(&mut self) -> PResult<Expr> {
        if self.at(P::LBrace) && (self.at_n(1, P::RBrace) || !self.brace_is_struct_literal()) {
            let block = self.parse_block()?;
            let span = block.span;

            return Ok(mk(ExprKind::Block(Box::new(block)), span));
        }

        self.parse_expr()
    }
}

/// Whether `operand` is only a value, which `inline` and `no_inline` have nothing to do with: they
/// mark a call or a procedure, and what a directive makes may be either.
fn is_plain_value(operand: &Expr) -> bool {
    match &operand.kind {
        ExprKind::Int(..)
        | ExprKind::Float(..)
        | ExprKind::Str(_)
        | ExprKind::Bool(_)
        | ExprKind::Null
        | ExprKind::Ident(..) => true,
        ExprKind::Member(base, ..) | ExprKind::Index(base, _) => is_plain_value(base),
        ExprKind::Unary(_, value)
        | ExprKind::Cast {
            value, ..
        } => is_plain_value(value),
        ExprKind::Binary(_, left, right) => is_plain_value(left) && is_plain_value(right),
        _ => false,
    }
}
