//! Statements and control flow.
use std::sync::Arc;

use super::{PResult, Parser};
use crate::ast::{
    AssignOp, BinOp, Block, Case, CheckBits, Expr, ExprKind, For, ForOver, Ident, Notes,
    PushContextDeferStmt, PushContextStmt, Stmt, StmtKind, SwitchStmt, UsingFilter,
    UsingFilterKind, UsingStmt, WhileStmt,
};
use crate::diagnostics::Code;
use crate::diagnostics::Diagnostic;
use crate::lexer::{P, Tok};
use crate::lexicon::is_using_filter;

/// Tokens `tagged_member_ahead` reads before it decides a statement has no union tag.
const TAG_LOOKAHEAD: usize = 256;

/// A word that starts a statement of its own kind (`parse_keyword_stmt`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Keyword {
    If,
    Ifx,
    While,
    For,
    Break,
    Continue,
    Remove,
    Return,
    Defer,
    Using,
    PushContext,
    Case,
}

impl Keyword {
    /// The spellings `of` knows.
    pub(super) const WORDS: [&'static str; 12] = [
        "if",
        "ifx",
        "while",
        "for",
        "break",
        "continue",
        "remove",
        "return",
        "defer",
        "using",
        "push_context",
        "case",
    ];

    pub(super) fn of(word: &str) -> Option<Keyword> {
        Some(match word {
            "if" => Keyword::If,
            "ifx" => Keyword::Ifx,
            "while" => Keyword::While,
            "for" => Keyword::For,
            "break" => Keyword::Break,
            "continue" => Keyword::Continue,
            "remove" => Keyword::Remove,
            "return" => Keyword::Return,
            "defer" => Keyword::Defer,
            "using" => Keyword::Using,
            "push_context" => Keyword::PushContext,
            "case" => Keyword::Case,
            _ => return None,
        })
    }

    /// Whether the word can only start a statement: `ifx` also starts an expression.
    pub(super) fn only_starts_statements(self) -> bool {
        self != Keyword::Ifx
    }
}

pub(super) fn stmt(kind: StmtKind, span: crate::source::Span) -> Stmt {
    Stmt {
        kind,
        span,
        notes: Notes::default(),
    }
}

fn assign_op(p: P) -> Option<AssignOp> {
    Some(match p {
        P::Eq => AssignOp::Assign,
        P::AddAssign => AssignOp::Op(BinOp::Add),
        P::SubAssign => AssignOp::Op(BinOp::Sub),
        P::MulAssign => AssignOp::Op(BinOp::Mul),
        P::DivAssign => AssignOp::Op(BinOp::Div),
        P::RemAssign => AssignOp::Op(BinOp::Rem),
        P::AndAssign => AssignOp::Op(BinOp::BitAnd),
        P::OrAssign => AssignOp::Op(BinOp::BitOr),
        P::XorAssign => AssignOp::Op(BinOp::BitXor),
        P::ShlAssign => AssignOp::Op(BinOp::Shl),
        P::ShrAssign => AssignOp::Op(BinOp::Shr),
        P::RotlAssign => AssignOp::Op(BinOp::Rotl),
        P::RotrAssign => AssignOp::Op(BinOp::Rotr),
        P::AndAndAssign => AssignOp::Op(BinOp::And),
        P::OrOrAssign => AssignOp::Op(BinOp::Or),
        _ => return None,
    })
}

impl Parser<'_> {
    pub(super) fn parse_block(&mut self) -> PResult<Block> {
        let start = self.expect(P::LBrace, "to start a block")?;
        let outer = std::mem::replace(&mut self.in_aggregate_body, false);
        let stmts = self.parse_stmts_until_close();

        self.in_aggregate_body = outer;
        let stmts = stmts?;
        let end = self.ide_close_block(start, "to close the block")?;

        Ok(Block {
            stmts,
            span: start.to(end),
            checks_off: crate::ast::CheckBits::NONE,
        })
    }

    /// Statements up to (not including) the closing `}`.
    pub(super) fn parse_stmts_until_close(&mut self) -> PResult<Vec<Stmt>> {
        let open = self.prev_span();
        let saved = std::mem::replace(&mut self.in_list, false);
        let stmts = self.list(|p| {
            while !p.at(P::RBrace) {
                if p.at_eof() {
                    if p.recovery.is_some() {
                        break;
                    }

                    return Err(p.unclosed_block(open, "to close the block"));
                }

                if p.ide_block_boundary(open) {
                    break;
                }

                p.poll_stop();
                p.parse_block_stmt(Some(open))?;
            }

            Ok(())
        })?;

        self.in_list = saved;
        Ok(stmts)
    }

    /// A statement, plus any `@notes` following it (on the same or later lines).
    pub(super) fn parse_stmt(&mut self) -> PResult<Stmt> {
        let mut statement = self.nested(Self::parse_stmt_inner)?;
        let notes = self.parse_notes();

        self.attach_notes(&mut statement, notes);
        Ok(statement)
    }

    fn parse_stmt_inner(&mut self) -> PResult<Stmt> {
        let start = self.span();

        match self.tok() {
            Tok::Punct(P::Semi) => {
                self.bump();
                Ok(stmt(StmtKind::Empty, start))
            }
            Tok::Punct(P::LBrace) => {
                let block = self.parse_block()?;
                let span = block.span;

                Ok(stmt(StmtKind::Block(block), span))
            }
            Tok::Punct(P::Backtick)
                if matches!(self.kw_at(1), Some("return" | "defer" | "push_context")) =>
            {
                // `` `push_context `` has a replacement only with `,defer_pop`.
                let replaced = self.kw_at(1) != Some("push_context")
                    || (self.at_n(2, P::Comma) && self.kw_at(3) == Some("defer_pop"));

                if replaced {
                    let span = self.span().to(self.token_at(1).span);

                    self.note_deprecated(Code::DeprecatedBacktick, span);
                }

                self.bump();
                self.parse_keyword_stmt(true)
            }
            Tok::Directive(name) => self.parse_directive_stmt(name.as_str()),
            Tok::Constant(constant) => self.parse_whole_constant(*constant),
            Tok::LayoutCheck => self.parse_layout_check(),
            Tok::Ident(_) => self.parse_keyword_stmt(false),
            _ => self.parse_terminated_simple(),
        }
    }

    fn parse_keyword_stmt(&mut self, backtick: bool) -> PResult<Stmt> {
        let keyword = self.kw().and_then(Keyword::of);

        if let Some(keyword) = keyword.filter(|k| !backtick && k.only_starts_statements()) {
            self.reject_keyword_before_colon(keyword)?;
        }

        match keyword {
            Some(Keyword::If) => self.parse_if(),
            Some(Keyword::Ifx) => self.parse_ifx_stmt(),
            Some(Keyword::While) => self.parse_while(),
            Some(Keyword::For) => self.parse_for(),
            Some(Keyword::Break) => self.parse_jump(StmtKind::Break),
            Some(Keyword::Continue) => self.parse_jump(StmtKind::Continue),
            Some(Keyword::Remove) => self.parse_jump(StmtKind::Remove),
            Some(Keyword::Return) => self.parse_return(backtick),
            Some(Keyword::Defer) => self.parse_defer(backtick),
            Some(Keyword::Using) => self.parse_using(),
            Some(Keyword::PushContext) => self.parse_push_context(backtick),
            Some(Keyword::Case) => {
                Err(self.error(Code::ParseCaseOutsideSwitch, "`case` outside of a switch"))
            }
            // A declaration or use of `else` is reported as the keyword it is, further on.
            None if self.at_kw("else")
                && matches!(
                    self.tok_at(1),
                    Tok::Ident(_) | Tok::Directive(_) | Tok::Punct(P::LBrace)
                ) =>
            {
                Err(self.error(Code::ParseExpectedToken, "`else` without an `if`"))
            }
            None => self.parse_terminated_simple(),
        }
    }

    // -- simple statements --------------------------------------------------

    /// `remove := 1;` or `for: int;`: the word starts a statement, so it would be read as that
    /// statement and only fail at the colon.
    fn reject_keyword_before_colon(&mut self, keyword: Keyword) -> PResult<()> {
        let declares = match self.tok_at(1) {
            Tok::Punct(P::ColonColon | P::ColonEq) => true,
            // `for :name` and `while: value` are loops.
            Tok::Punct(P::Colon) => !matches!(keyword, Keyword::For | Keyword::While),
            _ => false,
        };

        if !declares {
            return Ok(());
        }

        let name = self.ident("as the name")?;

        self.reject_keyword_name(name, false).map(drop)
    }

    /// Declaration, assignment or expression statement followed by `;`.
    pub(super) fn parse_terminated_simple(&mut self) -> PResult<Stmt> {
        let statement = self.parse_simple_stmt()?;

        self.end_stmt("after statement")?;
        Ok(statement)
    }

    /// Consumes the `;` ending a statement. Statements ending in `}` do not need one.
    pub(super) fn end_stmt(&mut self, context: &str) -> PResult<()> {
        // `x = #code case 1;` before `}`: the case took the `;` (and the statements after it).
        if self.eat(P::Semi) || self.ends_block() || (self.at_prev(P::Semi) && self.at(P::RBrace)) {
            return Ok(());
        }

        if self.in_code_stmt && matches!(self.tok(), Tok::Punct(P::RParen | P::RBracket | P::Comma))
        {
            return Ok(());
        }

        // A `;` before `??` would not help: there is no such operator.
        if self.at(P::Question) && self.at_n(1, P::Question) {
            return Err(self.expected("`;`", context));
        }

        let error = self.missing_semicolon(self.expected("`;`", context));
        // While typing, a line missing only its `;` is still a whole statement: keep it, so
        // its names stay navigable, and blame the end of that line rather than the next one.
        let line_end = self.prev_span();

        if self.newline_before()
            && let Some(errors) = self.recovery.as_mut()
        {
            errors.push(Diagnostic {
                span: line_end,
                ..error
            });
            return Ok(());
        }

        Err(error)
    }

    /// True if the previous token closed a brace body or a here-string: no `;` is needed.
    pub(super) fn ends_block(&self) -> bool {
        self.at_prev(P::RBrace) || self.pos == self.block_end || self.prev_is_here_string()
    }

    pub(super) fn attach_notes(&self, statement: &mut Stmt, notes: Vec<crate::ast::Note>) {
        if notes.is_empty() {
            return;
        }

        match &mut statement.kind {
            StmtKind::Decl(decl) | StmtKind::AddContext(decl) => {
                if let Some(decl) = std::sync::Arc::get_mut(decl) {
                    decl.notes.extend(notes);
                    return;
                }
            }
            _ => {}
        }

        statement.notes.extend(notes);
    }

    /// A declaration, assignment or expression, without its terminator.
    pub(super) fn parse_simple_stmt(&mut self) -> PResult<Stmt> {
        if self.tagged_member_ahead() {
            return self.parse_tagged_member();
        }

        if self.decl_modifiers_end(0).is_some() {
            return self.parse_modified_decl();
        }

        if self.decl_ahead(0) {
            return self.parse_decl(false, false);
        }

        let start = self.span();
        let first = self.parse_assign_target()?;

        self.finish_simple_stmt(start, first)
    }

    /// An assignment or expression statement after its first operand.
    fn finish_simple_stmt(&mut self, start: crate::source::Span, first: Expr) -> PResult<Stmt> {
        // An expression statement is one target and no operator: no list to collect.
        if !self.at_target_comma()
            && !matches!(self.tok(), Tok::Punct(p) if assign_op(*p).is_some())
        {
            let span = first.span;

            return Ok(stmt(StmtKind::Expr(first), span));
        }

        let lhs = self.list(|p| {
            p.item(first);

            while p.at_target_comma() {
                p.bump();

                let target = p.parse_assign_target()?;

                p.item(target);
            }

            Ok(())
        })?;

        let op = match self.tok() {
            Tok::Punct(p) => assign_op(*p),
            _ => None,
        };
        let Some(op) = op else {
            return Err(self.expected("an assignment", "after the expression list"));
        };

        self.bump();
        let op = match op {
            AssignOp::Op(op) => AssignOp::Op(self.shift_modifier(op)),
            AssignOp::Assign => AssignOp::Assign,
        };
        let rhs = self.list(|p| {
            let value = p.parse_value_expr()?;
            let mut second = true;

            p.item(value);

            while !p.in_list && p.eat(P::Comma) {
                let comma = p.prev_span();
                let value = p.parse_value_expr()?;

                p.item(value);

                if p.code_in_args && std::mem::take(&mut second) {
                    p.note_lenient(
                        crate::diagnostics::Code::MultiValueInCodeArgument,
                        comma.to(p.prev_span()),
                    );
                }
            }

            Ok(())
        })?;

        let span = start.to(self.prev_span());

        Ok(stmt(
            StmtKind::Assign {
                op,
                lhs,
                rhs,
            },
            span,
        ))
    }

    /// Whether a `,` here goes on with the targets of an assignment. A comma before a closer is
    /// a trailing one (`.[ #code 1 + 2, ]`), not a target list; inside an argument list
    /// (`f(#code a == b, limit = 1)`) it ends the `#code`.
    fn at_target_comma(&mut self) -> bool {
        self.at(P::Comma)
            && !self.in_list
            && !matches!(
                self.tok_at(1),
                Tok::Punct(P::RBracket | P::RParen | P::RBrace)
            )
    }

    /// An expression that may itself be an assignment (`end = p += 1;`, `-(a = b)`), which
    /// groups to the right.
    pub(super) fn parse_value_expr(&mut self) -> PResult<Expr> {
        let target = self.parse_expr()?;
        let op = match self.tok() {
            Tok::Punct(p) => assign_op(*p),
            _ => None,
        };
        let Some(op) = op else {
            return Ok(target);
        };

        self.bump();

        let value = self.parse_value_expr()?;
        let span = target.span.to(value.span);

        Ok(Expr {
            kind: crate::ast::ExprKind::Assign {
                op,
                target: Box::new(target),
                value: Box::new(value),
            },
            span,
            parens: None,
            id: crate::ast::AstId::fresh(),
        })
    }

    /// One target of an assignment list. `ok=, x.* = f();` marks `ok` as assigned (the form
    /// declarations use for existing names, `ok=, y := f();`); toml-jai writes it here too.
    fn parse_assign_target(&mut self) -> PResult<Expr> {
        if matches!(self.tok(), Tok::Ident(_)) && self.at_n(1, P::Eq) && self.at_n(2, P::Comma) {
            let name = self.ident("as assignment target")?;

            self.bump();

            return Ok(Expr {
                kind: crate::ast::ExprKind::Ident(name.name),
                span: name.span,
                parens: None,
                id: crate::ast::AstId::fresh(),
            });
        }

        self.parse_expr()
    }

    /// `TAG ,, member: T;` inside a tagged union: an expression (`.A`, `4`, `-12`, `u16`)
    /// followed by two commas before the statement ends. A tag is a few tokens, so the look
    /// stops after `TAG_LOOKAHEAD`; without that, a run of statements that never end (text being
    /// typed, recovered from one statement at a time) is read through to its end by each one.
    fn tagged_member_ahead(&mut self) -> bool {
        let mut depth = 0usize;

        for n in 0..TAG_LOOKAHEAD {
            self.ensure(n);

            match self.tok_at(n) {
                Tok::Eof => return false,
                Tok::Punct(P::LParen | P::LBracket | P::DotBracket) => depth += 1,
                Tok::Punct(P::RParen | P::RBracket) => match depth.checked_sub(1) {
                    Some(d) => depth = d,
                    None => return false,
                },
                // A `::` ends the look too: a tag is an expression, which holds none.
                Tok::Punct(P::Semi | P::LBrace | P::RBrace | P::Colon | P::ColonColon)
                    if depth == 0 =>
                {
                    return false;
                }
                Tok::Punct(P::Comma) if depth == 0 => {
                    self.ensure(n + 1);

                    return n > 0 && self.at_n(n + 1, P::Comma);
                }
                _ => {}
            }
        }

        false
    }

    fn parse_tagged_member(&mut self) -> PResult<Stmt> {
        let tag = self.parse_expr()?;

        self.expect(P::Comma, "after the union tag")?;
        self.expect(P::Comma, "after the union tag")?;
        let mut member = self.parse_simple_stmt()?;

        if let StmtKind::Decl(decl) = &mut member.kind
            && let Some(decl) = std::sync::Arc::get_mut(decl)
        {
            decl.rare_mut().union_tag = Some(tag);
        }

        Ok(member)
    }

    // -- control flow -------------------------------------------------------

    fn parse_if(&mut self) -> PResult<Stmt> {
        let start = self.bump();
        let complete_first = self.at_directive("complete");

        if complete_first {
            self.bump();
        }

        // Only `while` declares in its condition (the loop's name); `if name := x` is a mistake.
        if let Tok::Ident(name) = self.tok()
            && self.at_n(1, P::ColonEq)
        {
            return Err(self
                .error(
                    Code::ParseIfDeclaration,
                    format!("an `if` condition cannot declare `{name}`"),
                )
                .with_help(format!(
                    "declare `{name}` before the `if` and test it there"
                )));
        }

        let cond = self.parse_expr()?;

        if self.at(P::Eq) {
            return Err(self.comparison_expected());
        }

        if self.at(P::EqEq) {
            return self.parse_switch(start, cond, complete_first);
        }

        let mut flags = Vec::new();

        self.skip_check_flags(&mut flags);
        self.eat_kw("then");
        let then_branch = Box::new(no_checks_if(self.parse_stmt()?, check_bits(&flags)));
        let else_branch = if self.eat_kw("else") {
            Some(Box::new(self.parse_stmt()?))
        } else {
            None
        };
        let span = start.to(self.prev_span());

        Ok(stmt(
            StmtKind::If {
                cond: Box::new(cond),
                then_branch,
                else_branch,
            },
            span,
        ))
    }

    /// `ifx` at the start of a statement. When a branch assigns (`ifx c then a = 1 else a = 2;`,
    /// as toml-jai writes) it is an `if` statement, otherwise an expression statement. Each part is parsed once and the
    /// form chosen afterwards: parsing the statement form and reparsing as an expression when
    /// it did not fit doubled the work for every nested `ifx`.
    fn parse_ifx_stmt(&mut self) -> PResult<Stmt> {
        // `ifx :: ...` declares a name.
        if self.tagged_member_ahead() || self.decl_modifiers_end(0).is_some() || self.decl_ahead(0)
        {
            return self.parse_terminated_simple();
        }

        let start = self.bump();
        let cond = self.parse_expr()?;

        // `ifx value == { case ...; }` is a switch, as `if` is.
        if self.at(P::EqEq) {
            return self.parse_switch(start, cond, false);
        }

        if !self.eat_kw("then") {
            let ifx = self.parse_ifx_after(start, cond, false)?;
            return self.finish_expr_stmt(start, ifx);
        }

        let then_branch = self.parse_ifx_branch()?;
        let else_branch = if self.eat_kw("else") {
            Some(self.parse_ifx_branch()?)
        } else {
            None
        };
        let assigns = |s: &Stmt| matches!(s.kind, StmtKind::Assign { .. });

        if assigns(&then_branch) || else_branch.as_ref().is_some_and(assigns) {
            self.end_stmt("after statement")?;
            let span = start.to(self.prev_span());

            return Ok(stmt(
                StmtKind::If {
                    cond: Box::new(cond),
                    then_branch: Box::new(then_branch),
                    else_branch: else_branch.map(Box::new),
                },
                span,
            ));
        }

        let value = |branch: Stmt| {
            match branch.kind {
            StmtKind::Expr(e) => Ok(Box::new(e)),
            _ => Err(crate::diagnostics::Diagnostic::new(
                Code::ParseExpectedExpressionAssignment,
                branch.span,
                "expected an expression or an assignment in this `ifx` branch",
            )
            .with_help(
                "an `ifx` branch gives a value: declare the variable before the `ifx` and use it here",
            )),
        }
        };
        let then_value = Some(value(then_branch)?);
        let else_value = else_branch.map(value).transpose()?;
        let span = start.to(self.prev_span());
        let ifx = super::expr::mk(
            crate::ast::ExprKind::Ifx {
                cond: Box::new(cond),
                then_value,
                else_value,
                is_static: false,
            },
            span,
        );

        self.finish_expr_stmt(start, ifx)
    }

    /// One branch of a statement-level `ifx`: a block, or an assignment or expression.
    fn parse_ifx_branch(&mut self) -> PResult<Stmt> {
        if self.at(P::LBrace) {
            let value = self.parse_branch_value()?;
            let span = value.span;

            return Ok(stmt(StmtKind::Expr(value), span));
        }

        if self.paren_assignment_ahead() {
            // `ifx c then (a = 1) else (a = 2);`
            self.bump();
            let inner = self.parse_simple_stmt()?;

            self.expect(P::RParen, "after the assignment")?;

            return Ok(inner);
        }

        self.parse_simple_stmt()
    }

    /// Whether the `(` ahead encloses an assignment (`(a = 1)`), as opposed to an expression.
    fn paren_assignment_ahead(&mut self) -> bool {
        if !self.at(P::LParen) {
            return false;
        }

        let Some(close) = self.matching_paren(0) else {
            return false;
        };
        let mut depth = 0usize;

        for token in crate::work::counted(&self.toks[self.pos + 1..close]) {
            match &token.tok {
                Tok::Punct(P::LParen | P::LBracket | P::LBrace) => depth += 1,
                Tok::Punct(P::RParen | P::RBracket | P::RBrace) => {
                    depth = depth.saturating_sub(1);
                }
                Tok::Punct(
                    P::Eq
                    | P::AddAssign
                    | P::SubAssign
                    | P::MulAssign
                    | P::DivAssign
                    | P::RemAssign
                    | P::AndAssign
                    | P::OrAssign
                    | P::XorAssign
                    | P::ShlAssign
                    | P::ShrAssign,
                ) if depth == 0 => return true,
                _ => {}
            }
        }

        false
    }

    /// The rest of a simple statement whose first operand, `first`, is parsed already.
    fn finish_expr_stmt(&mut self, start: crate::source::Span, first: Expr) -> PResult<Stmt> {
        let first = self.postfix_loop(first, true)?;
        let first = self.parse_binary_after(first, 0)?;
        let statement = self.finish_simple_stmt(start, first)?;

        self.end_stmt("after statement")?;
        Ok(statement)
    }

    /// At `==` of `if value == { case ...; }`.
    fn parse_switch(
        &mut self,
        start: crate::source::Span,
        value: Expr,
        complete_first: bool,
    ) -> PResult<Stmt> {
        self.bump();
        let complete = complete_first || self.at_directive("complete");

        if self.at_directive("complete") {
            self.bump();
        }

        let header = start.to(self.span());
        let cases = self.parse_cases()?;
        let span = start.to(self.prev_span());

        Ok(stmt(
            StmtKind::Switch(Box::new(SwitchStmt {
                value,
                cases,
                complete,
                header,
            })),
            span,
        ))
    }

    /// `{ case a, b; ...; case; ... }` including both braces.
    pub(super) fn parse_cases(&mut self) -> PResult<Vec<Case>> {
        self.expect(P::LBrace, "to start the switch body")?;
        let cases = self.list(Self::collect_cases)?;

        self.expect(P::RBrace, "to end the switch body")?;
        Ok(cases)
    }

    fn collect_cases(&mut self) -> PResult<()> {
        while !self.at(P::RBrace) {
            // While typing, a statement that is not a `case` is reported where it is, like the
            // compiler does with each one, and skipped, so what follows still reads as cases.
            if !self.at_kw("case") && !self.at_eof() && self.recovery.is_some() {
                let error = self.expected("`case`", "in switch body");
                let start = self.span();

                self.parse_stmt()?;
                let span = start.to(self.prev_span());

                if let Some(errors) = self.recovery.as_mut() {
                    errors.push(Diagnostic {
                        span,
                        ..error
                    });
                }

                continue;
            }

            let case = self.parse_case()?;

            self.item(case);
        }

        Ok(())
    }

    pub(super) fn parse_case(&mut self) -> PResult<Case> {
        let start = self.span();

        if !self.eat_kw("case") {
            return Err(self.expected("`case`", "in switch body"));
        }

        let values = self.list(|p| {
            while !matches!(p.tok(), Tok::Punct(P::Semi | P::Colon | P::LBrace)) {
                let value = p.parse_expr()?;

                p.item(value);

                if !p.eat(P::Comma) {
                    break;
                }
            }

            Ok(())
        })?;

        if !(self.eat(P::Semi) || self.eat(P::Colon) || self.at(P::LBrace)) {
            return Err(self.missing_semicolon(self.expected("`;`", "after the case values")));
        }

        let mut through = false;
        let body = self.list(|p| {
            while !p.at(P::RBrace) && !p.at_kw("case") {
                if p.at_eof() {
                    return Err(p.expected("`}`", "to end the switch body"));
                }

                if p.at_directive("through") {
                    p.bump();
                    p.end_stmt("after `#through`")?;
                    through = true;

                    break;
                }

                let statement = p.parse_stmt()?;

                p.item(statement);
            }

            Ok(())
        })?;

        Ok(Case {
            values,
            body,
            through,
            span: start.to(self.prev_span()),
        })
    }

    fn parse_while(&mut self) -> PResult<Stmt> {
        let start = self.bump();
        let label = if self.at(P::Colon) && matches!(self.tok_at(1), Tok::Ident(_)) {
            self.bump();
            Some(self.ident("as loop name")?)
        } else {
            None
        };
        // `while name := cond` labels the loop for `break name`.
        let tick = usize::from(self.at(P::Backtick));
        let mut bind_label = false;
        let mut backtick_label = false;
        let label = if label.is_none()
            && matches!(self.tok_at(tick), Tok::Ident(_))
            && self.at_n(tick + 1, P::ColonEq)
        {
            backtick_label = self.eat(P::Backtick);
            let name = self.ident("as loop name")?;

            self.bump();
            bind_label = true;
            Some(name)
        } else {
            label
        };
        let cond = self.parse_expr()?;

        if self.at(P::Eq) {
            return Err(self.comparison_expected());
        }

        let mut flags = Vec::new();

        self.skip_check_flags(&mut flags);
        self.eat_kw("then");
        let body = Box::new(no_checks_if(self.parse_stmt()?, check_bits(&flags)));
        let span = start.to(self.prev_span());

        Ok(stmt(
            StmtKind::While(Box::new(WhileStmt {
                label,
                bind_label,
                backtick_label,
                cond,
                body,
            })),
            span,
        ))
    }

    fn parse_for(&mut self) -> PResult<Stmt> {
        let start = self.bump();
        let mut iterator = None;
        let (mut flags, mut reverse, mut by_pointer) = (Vec::new(), false, false);
        let (mut pointer_if, mut reverse_if) = (None, None);

        loop {
            match self.tok() {
                // `for :name` picks a for_expansion; it may follow `<` / `*` (`for < :iter x: c`).
                Tok::Punct(P::Colon)
                    if iterator.is_none() && matches!(self.tok_at(1), Tok::Ident(_)) =>
                {
                    self.bump();
                    iterator = Some(self.parse_for_expansion_path()?);

                    continue;
                }
                Tok::Directive(name) if !super::directive::directive_starts_expr(name.as_str()) => {
                    let ident = Ident {
                        name: *name,
                        span: self.span(),
                    };

                    flags.push(ident);
                }
                Tok::Punct(P::Lt) => reverse = true,
                Tok::Punct(P::Star) => by_pointer = true,
                // Conditional forms: `for *=cond <=cond it: items`.
                Tok::Punct(P::MulAssign) => {
                    self.bump();
                    pointer_if = Some(self.parse_unary()?);
                    self.eat(P::Comma);

                    continue;
                }
                Tok::Punct(P::Le) => {
                    self.bump();
                    reverse_if = Some(self.parse_unary()?);
                    self.eat(P::Comma);

                    continue;
                }
                _ => break,
            }

            self.bump();
        }

        let (mut it, mut index) = (None, None);
        let mut backticks = [false; 2];

        if self.for_names_ahead() {
            backticks[0] = self.eat(P::Backtick);
            it = Some(self.ident("as iterator name")?);

            if self.eat(P::Comma) {
                backticks[1] = self.eat(P::Backtick);
                index = Some(self.ident("as index name")?);
            }

            self.bump();
        }

        let first = self.parse_expr()?;
        let over = if self.eat(P::DotDot) {
            ForOver::Range(first, self.parse_expr()?)
        } else {
            if matches!(
                first.kind,
                ExprKind::ArrayLit {
                    ty: None,
                    ..
                }
            ) {
                self.note_lenient(crate::diagnostics::Code::ForOverArrayLiteral, first.span);
            }

            ForOver::Collection(first)
        };

        self.skip_check_flags(&mut flags);
        self.eat_kw("then");
        let body = Box::new(self.parse_stmt()?);
        let span = start.to(self.prev_span());
        let node = For {
            id: crate::ast::AstId::fresh(),
            it,
            index,
            by_pointer,
            reverse,
            pointer_if,
            reverse_if,
            iterator,
            backticks,
            over,
            body,
            flags,
        };

        Ok(stmt(StmtKind::For(Box::new(node)), span))
    }

    /// The name after `for :`: `name`, `Module.name`, `value.Constant`, or a longer chain.
    fn parse_for_expansion_path(&mut self) -> PResult<Expr> {
        let first = self.ident("as iterator name")?;
        let mut path = Expr {
            kind: ExprKind::Ident(first.name),
            span: first.span,
            parens: None,
            id: crate::ast::AstId::fresh(),
        };

        while self.at(P::Dot) && matches!(self.tok_at(1), Tok::Ident(_)) {
            self.bump();
            let member = self.ident("after `.`")?;
            let span = path.span.to(member.span);

            path = Expr {
                kind: ExprKind::Member(Box::new(path), member),
                span,
                parens: None,
                id: crate::ast::AstId::fresh(),
            };
        }

        Ok(path)
    }

    /// At `name :` or `name, index :`.
    fn for_names_ahead(&mut self) -> bool {
        self.ensure(1);

        let mut i = usize::from(matches!(self.tok_at(0), Tok::Punct(P::Backtick)));

        if !matches!(self.tok_at(i), Tok::Ident(_)) {
            return false;
        }

        i += 1;
        self.ensure(i + 1);

        if matches!(self.tok_at(i), Tok::Punct(P::Comma)) {
            i += 1;
            i += usize::from(matches!(self.tok_at(i), Tok::Punct(P::Backtick)));
            self.ensure(i);

            if !matches!(self.tok_at(i), Tok::Ident(_)) {
                return false;
            }

            i += 1;
            self.ensure(i);
        }

        matches!(self.tok_at(i), Tok::Punct(P::Colon))
    }

    /// `#no_abc` / `#no_aoc` after a loop or `if` header (array-bounds / arithmetic-overflow checks).
    pub(super) fn skip_check_flags(&mut self, flags: &mut Vec<Ident>) {
        while matches!(self.directive(), Some("no_abc" | "no_aoc")) {
            if let Tok::Directive(name) = self.tok() {
                flags.push(Ident {
                    name: *name,
                    span: self.span(),
                });
            }

            self.bump();
        }
    }

    /// `break`, `continue` and `remove`, each with an optional label.
    fn parse_jump(&mut self, make: fn(Option<Ident>) -> StmtKind) -> PResult<Stmt> {
        let start = self.bump();
        let label = if matches!(self.tok(), Tok::Ident(_)) {
            Some(self.ident("as label")?)
        } else {
            None
        };

        self.end_stmt("after the statement")?;
        Ok(stmt(make(label), start.to(self.prev_span())))
    }

    fn parse_return(&mut self, mut backtick: bool) -> PResult<Stmt> {
        let start = self.bump();
        let mut values = Vec::new();

        // `return,invoker`: leaves the procedure that invoked the macro, as `` `return `` does.
        // `return,macro_constant`: the macro's result is a compile-time constant.
        let mut macro_constant = false;

        if self.at_attached_flag("invoker") {
            self.bump();
            self.bump();
            backtick = true;
        } else if self.at_attached_flag("macro_constant") {
            self.bump();
            self.bump();
            macro_constant = true;
        }

        // `f(#code return)`: the code ends at the argument list's `)` or `,`.
        let ends_code = |parser: &Self| {
            parser.in_code_stmt
                && matches!(parser.tok(), Tok::Punct(P::RParen | P::RBracket | P::Comma))
        };

        // `return (value = x, success = y);` returns the named values as `return value = x,
        // success = y;` does.
        let parenthesized = self.at(P::LParen)
            && self.matching_paren(0).is_some_and(|close| {
                let after = close + 1 - self.pos;

                self.ensure(after);

                self.has_top_level_comma(self.pos + 1, close)
                    && matches!(self.tok_at(after), Tok::Punct(P::Semi | P::RBrace))
                    && matches!(self.tok_at(1), Tok::Ident(_))
                    && self.at_n(2, P::Eq)
            });

        if parenthesized {
            self.bump();
        }

        while !matches!(self.tok(), Tok::Punct(P::Semi | P::RBrace)) && !ends_code(self) {
            values.push(self.parse_arg()?);

            if !self.eat(P::Comma) {
                break;
            }
        }

        if parenthesized {
            self.expect(P::RParen, "to close the returned values")?;
        }

        self.end_stmt("after `return`")?;

        Ok(stmt(
            StmtKind::Return {
                values,
                backtick,
                macro_constant,
            },
            start.to(self.prev_span()),
        ))
    }

    /// `,name` written directly after the previous token, as in `return,invoker`.
    fn at_attached_flag(&self, name: &str) -> bool {
        self.at(P::Comma)
            && self.span().start == self.prev_span().end
            && self.kw_at(1) == Some(name)
            && self.token_at(1).span.start == self.span().end
    }

    /// `(scope)` after `defer,scope` or `defer_pop`.
    fn parse_scope_flag_arg(&mut self, what: &str) -> PResult<Box<Expr>> {
        self.expect(P::LParen, what)?;
        let scope = self.parse_expr()?;

        self.expect(P::RParen, "after the scope")?;
        Ok(Box::new(scope))
    }

    fn parse_defer(&mut self, backtick: bool) -> PResult<Stmt> {
        let start = self.bump();
        let scope = if self.at_attached_flag("scope") {
            self.bump();
            self.bump();
            Some(self.parse_scope_flag_arg("after `defer,scope`")?)
        } else {
            None
        };

        if self.at(P::Semi) {
            return Err(crate::diagnostics::Diagnostic::new(
                Code::ParseDeferNeedsStatement,
                self.span(),
                "`defer` needs a statement to defer",
            ));
        }

        let body = Box::new(self.parse_stmt()?);

        Ok(stmt(
            StmtKind::Defer {
                body,
                backtick,
                scope,
            },
            start.to(self.prev_span()),
        ))
    }

    fn parse_push_context(&mut self, backtick: bool) -> PResult<Stmt> {
        let start = self.bump();

        if self.at(P::LBrace) {
            // `push_context { ... }` pushes a copy of the current context.
            let context = super::expr::mk(crate::ast::ExprKind::Context, start);
            let body = Box::new(self.parse_stmt()?);

            return Ok(stmt(
                StmtKind::PushContext(Box::new(PushContextStmt {
                    backtick,
                    context,
                    body,
                    bare: true,
                })),
                start.to(self.prev_span()),
            ));
        }

        if self.at(P::Comma) && self.kw_at(1) == Some("defer_pop") {
            self.bump();
            self.bump();
            // `push_context,defer_pop(scope) ctx;`: told from a parenthesized context by what
            // follows the `)`.
            let scope = if self.at(P::LParen)
                && self.span().start == self.prev_span().end
                && self.matching_paren(0).is_some_and(|close| {
                    self.ensure(close + 1 - self.pos);

                    !matches!(self.tok_at(close + 1 - self.pos), Tok::Punct(P::Semi))
                }) {
                Some(*self.parse_scope_flag_arg("after `defer_pop`")?)
            } else {
                None
            };
            // `push_context,defer_pop;` pushes a copy of the current context, like `push_context { }`.
            let bare = self.at(P::Semi);
            let context = if bare {
                super::expr::mk(crate::ast::ExprKind::Context, start)
            } else {
                self.parse_expr()?
            };

            self.end_stmt("after 'push_context,defer_pop'")?;

            return Ok(stmt(
                StmtKind::PushContextDefer(Box::new(PushContextDeferStmt {
                    context,
                    bare,
                    backtick,
                    scope,
                })),
                start.to(self.prev_span()),
            ));
        }

        let context = self.parse_expr()?;
        let body = Box::new(self.parse_stmt()?);

        if !matches!(body.kind, StmtKind::Block(_)) {
            self.note_lenient(crate::diagnostics::Code::PushContextStatement, body.span);
        }

        Ok(stmt(
            StmtKind::PushContext(Box::new(PushContextStmt {
                backtick,
                context,
                body,
                bare: false,
            })),
            start.to(self.prev_span()),
        ))
    }

    /// `using x;`, `using,only(a, b) x;`, or `using x: T;` (a declaration).
    fn parse_using(&mut self) -> PResult<Stmt> {
        let start = self.span();

        if self.decl_modifiers_end(0).is_some() {
            return self.parse_terminated_simple();
        }

        self.bump();
        let filter = self.parse_using_filter()?;

        // `using,only(a, b) #import "M";` imports just those names.
        if self.at_directive("import") {
            let mut import = self.parse_import(None, start)?;

            self.end_stmt("after `#import`")?;

            if let StmtKind::Import(i) = &mut import.kind
                && let Some(i) = Arc::get_mut(i)
            {
                i.using = Some(filter);
            }

            return Ok(import);
        }

        let value = self.parse_expr()?;

        self.end_stmt("after `using`")?;
        Ok(stmt(
            StmtKind::Using(Box::new(UsingStmt {
                value,
                filter,
            })),
            start.to(self.prev_span()),
        ))
    }

    pub(super) fn parse_using_filter(&mut self) -> PResult<UsingFilter> {
        if !(self.at(P::Comma) && self.kw_at(1).is_some_and(is_using_filter)) {
            return Ok(UsingFilter::None);
        }

        self.bump();
        let kind = self.ident("as using filter")?;

        if kind.name.as_str() == "no_parameters" {
            return Ok(UsingFilter::NoParameters);
        }

        let computed_kind = match kind.name.as_str() {
            "only" => UsingFilterKind::Only,
            "except" => UsingFilterKind::Except,
            _ => UsingFilterKind::Map,
        };

        // `using,except .["x", "y"] name: T;`
        if !self.at(P::LParen) {
            return Ok(UsingFilter::Computed {
                kind: computed_kind,
                expr: self.parse_postfix(true)?,
            });
        }

        self.bump();

        if self.at(P::DotBracket) || computed_kind == UsingFilterKind::Map && !self.at_n(1, P::Eq) {
            let list = self.parse_expr()?;

            self.expect(P::RParen, "to end the using filter")?;

            return Ok(UsingFilter::Computed {
                kind: computed_kind,
                expr: list,
            });
        }

        let mut names = Vec::new();
        let mut pairs = Vec::new();

        while !self.at(P::RParen) {
            let name = self.ident("in using filter")?;

            if self.eat(P::Eq) {
                pairs.push((name, self.ident("in using filter")?));
            } else {
                names.push(name);
            }

            if !self.eat(P::Comma) {
                break;
            }
        }

        self.expect(P::RParen, "to end the using filter")?;
        Ok(match kind.name.as_str() {
            "only" => UsingFilter::Only(names),
            "except" => UsingFilter::Except(names),
            _ => UsingFilter::Map(pairs),
        })
    }
}

/// The checks the `#no_abc` / `#no_aoc` among `flags` turn off.
pub fn check_bits(flags: &[Ident]) -> CheckBits {
    let named = |name: &str| flags.iter().any(|f| f.name.as_str() == name);
    let mut checks = CheckBits::NONE;

    if named("no_abc") {
        checks = checks.with(CheckBits::NO_ABC);
    }

    if named("no_aoc") {
        checks = checks.with(CheckBits::NO_AOC);
    }

    checks
}

/// `body` as a block with bounds checks (`no_abc`) and / or arithmetic overflow checks (`no_aoc`) off
/// (`#no_abc { }`, a flagged loop or `if`).
pub(super) fn no_checks_if(body: Stmt, checks_off: CheckBits) -> Stmt {
    if checks_off.is_empty() {
        return body;
    }

    if let StmtKind::Block(mut block) = body.kind {
        block.checks_off = block.checks_off.with(checks_off);
        Stmt {
            kind: StmtKind::Block(block),
            ..body
        }
    } else {
        let span = body.span;

        stmt(
            StmtKind::Block(Block {
                stmts: vec![body],
                span,
                checks_off,
            }),
            span,
        )
    }
}
