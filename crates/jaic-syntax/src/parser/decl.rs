//! Declarations: names, types, values, modifiers (`using`, `#as`) and trailing flags.
use std::sync::Arc;

use super::stmt::stmt;
use super::{PResult, Parser};
use crate::ast::{
    AstId, Decl, DeclKind, DeclRare, DeclValue, Expr, ExprKind, Foreign, ForeignName, Ident, Notes,
    Stmt, StmtKind, UsingFilter,
};
use crate::diagnostics::Code;
use crate::diagnostics::Diagnostic;
use crate::few::Few;
use crate::intern::Sym;
use crate::lexer::{P, Tok};
use crate::lexicon::is_using_filter;

/// Directives that may trail a declaration (`x: int #align 16;`).
struct DeclNames {
    names: Few<Ident>,
    existing: Vec<bool>,
    targets: Vec<Option<Expr>>,
    backticks: Vec<bool>,
}

const DECL_FLAGS: &[&str] = &["no_reset", "elsewhere", "deprecated", "program_export"];

impl Parser<'_> {
    // -- declarations -------------------------------------------------------

    /// At offset `n`: ``[`]name {, name} :``, `::` or `:=`, an `operator` declaration, or a
    /// mixed list such as `a=, b := f()` / `a:, b = f()`.
    pub(super) fn decl_ahead(&mut self, n: usize) -> bool {
        let mut i = n;

        self.ensure(i);

        if matches!(self.tok_at(i), Tok::Punct(P::Backtick)) {
            i += 1;
        }

        if self.kw_at(i) == Some("operator") && self.operator_end(i + 1).is_some() {
            return true;
        }

        let (mut declared_marker, mut assigned_marker, mut place) = (false, false, false);

        loop {
            self.ensure(i + 1);

            if i > n && matches!(self.tok_at(i), Tok::Punct(P::Backtick)) {
                i += 1;
            }

            if !matches!(self.tok_at(i), Tok::Ident(_)) {
                return false;
            }

            // A mixed list may assign to a place that is not a plain name (`ok:, t.str = f()`).
            match self.place_end(i) {
                Some(end) if end > i + 1 => {
                    place = true;
                    i = end;
                }
                _ => i += 1,
            }

            self.ensure(i);

            // Nothing after a `::` is read: the lexer stops there, for the parse to step over a
            // value in the text.
            if matches!(self.tok_at(i), Tok::Punct(P::Eq | P::Colon)) {
                self.ensure(i + 1);

                match (self.tok_at(i), self.tok_at(i + 1)) {
                    (Tok::Punct(P::Eq), Tok::Punct(P::Comma | P::ColonEq)) => {
                        assigned_marker = true;
                        i += 1;
                    }
                    (Tok::Punct(P::Colon), Tok::Punct(P::Comma)) => {
                        declared_marker = true;
                        i += 1;
                    }
                    _ => {}
                }
            }

            if !matches!(self.tok_at(i), Tok::Punct(P::Comma)) {
                return match self.tok_at(i) {
                    // Only a mixed list assigns to places: `t.x, y := f()` is not a declaration.
                    Tok::Punct(P::ColonEq) if place => assigned_marker,
                    Tok::Punct(P::Colon | P::ColonColon) if place => false,
                    Tok::Punct(P::Colon | P::ColonColon | P::ColonEq) => true,
                    Tok::Punct(P::Eq) => declared_marker,
                    _ => false,
                };
            }

            i += 1;
        }
    }

    /// For a name at offset `n` followed by members, indexes and dereferences (`t.items[i].*`),
    /// the offset after them.
    fn place_end(&mut self, n: usize) -> Option<usize> {
        let mut i = n + 1;

        loop {
            self.ensure(i);

            if matches!(self.tok_at(i), Tok::Punct(P::Dot)) {
                self.ensure(i + 1);
            }

            match self.tok_at(i) {
                Tok::Punct(P::Dot) if matches!(self.tok_at(i + 1), Tok::Ident(_)) => i += 2,
                Tok::Punct(P::DotStar) => i += 1,
                Tok::Punct(P::LBracket) => i = self.bracket_end(i)?,
                _ => return Some(i),
            }
        }
    }

    /// Offset after leading `using[,filter]` / `#as` modifiers if a declaration follows them.
    pub(super) fn decl_modifiers_end(&mut self, n: usize) -> Option<usize> {
        let mut i = n;

        loop {
            self.ensure(i);

            if self.kw_at(i) == Some("using") {
                i = self.using_filter_end(i + 1);
            } else if matches!(self.directive_at(i), Some("as" | "no_reset")) {
                i += 1;
            } else {
                break;
            }
        }

        (i > n && self.decl_ahead(i)).then_some(i)
    }

    /// Offset after an optional `,only(..)` / `,except(..)` / `,map(..)` / `,no_parameters` starting at offset `n`.
    fn using_filter_end(&mut self, n: usize) -> usize {
        self.ensure(n + 1);

        if !(self.at_n(n, P::Comma) && self.kw_at(n + 1).is_some_and(is_using_filter)) {
            return n;
        }

        self.ensure(n + 2);

        // The one filter with no list of its own.
        if self.kw_at(n + 1) == Some("no_parameters") {
            return n + 2;
        }

        if self.at_n(n + 2, P::DotBracket) {
            return self.bracket_end(n + 2).unwrap_or(n);
        }

        if !self.at_n(n + 2, P::LParen) {
            return self.computed_filter_end(n + 2).unwrap_or(n);
        }

        match self
            .at_n(n + 2, P::LParen)
            .then(|| self.matching_paren(n + 2))
            .flatten()
        {
            Some(close) => close - self.pos + 1,
            None => n,
        }
    }

    /// For a filter written as a bare expression, the offset where the declaration after it begins.
    fn computed_filter_end(&mut self, from: usize) -> Option<usize> {
        let mut depth = 0usize;

        for i in from.. {
            self.ensure(i);

            match self.tok_at(i) {
                Tok::Punct(P::LParen | P::LBracket | P::LBrace | P::DotBracket | P::DotBrace) => {
                    depth += 1;
                    continue;
                }
                Tok::Punct(P::RParen | P::RBracket | P::RBrace) => {
                    depth = depth.checked_sub(1)?;
                    continue;
                }
                Tok::Punct(P::Semi) | Tok::Eof => return None,
                _ => {}
            }

            if depth == 0 && i > from && self.decl_ahead(i) {
                return Some(i);
            }
        }

        None
    }

    /// `using,except(x) #as name: T`: consumes the modifiers, then the declaration.
    pub(super) fn parse_modified_decl(&mut self) -> PResult<Stmt> {
        let (mut using, mut as_, mut filter) = (false, false, UsingFilter::None);
        let mut flags = Vec::new();

        loop {
            if self.at_kw("using") {
                self.bump();
                using = true;
                filter = self.parse_using_filter()?;
            } else if self.at_directive("as") {
                self.bump();
                as_ = true;
            } else if self.at_directive("no_reset") {
                flags.push(Ident {
                    name: Sym::intern("no_reset"),
                    span: self.bump(),
                });
            } else {
                break;
            }
        }

        let mut declaration = self.parse_decl(using, as_)?;

        if let StmtKind::Decl(decl) = &mut declaration.kind
            && let Some(decl) = Arc::get_mut(decl)
        {
            for flag in flags {
                decl.rare_mut().flags.push(flag);
            }
        }

        match &mut declaration.kind {
            StmtKind::Decl(decl) if !matches!(filter, UsingFilter::None) => {
                if let Some(decl) = Arc::get_mut(decl) {
                    decl.rare_mut().using_filter = Some(filter);
                }
            }
            // `using X :: #import "M"` (with or without a filter) imports the names too.
            StmtKind::Import(import) if using => {
                if let Some(import) = Arc::get_mut(import) {
                    import.using = Some(filter);
                }
            }
            _ => {}
        }

        Ok(declaration)
    }

    /// For `operator <punct>... ::` starting at the first punctuation token, the offset of `::`.
    fn operator_end(&mut self, from: usize) -> Option<usize> {
        let mut i = from;

        while i < from + 4 {
            self.ensure(i);

            match self.tok_at(i) {
                Tok::Punct(P::ColonColon) if i > from => return Some(i),
                Tok::Punct(P::Colon | P::ColonEq | P::ColonColon | P::Comma | P::Semi | P::Dot) => {
                    return None;
                }
                Tok::Punct(_) => i += 1,
                _ => return None,
            }
        }

        None
    }

    /// Declaration without its terminator. The cursor is at the first name (or backtick).
    pub(super) fn parse_decl(&mut self, using: bool, as_: bool) -> PResult<Stmt> {
        let start = self.span();
        let backtick = self.eat(P::Backtick);
        let DeclNames {
            names,
            existing,
            targets,
            backticks,
        } = self.parse_decl_names(backtick)?;
        let backtick_names = if backticks.iter().any(|&b| b) {
            let mut all = backticks;

            all[0] = backtick;
            all
        } else {
            Vec::new()
        };
        let mut decl = Decl {
            id: AstId::fresh(),
            names,
            kind: DeclKind::Var,
            ty: None,
            value: DeclValue::default(),
            using,
            as_,
            backtick: backtick && backtick_names.is_empty(),
            notes: Notes::default(),
            span: start,
            rare: None,
        };

        // Only a list of names with markers or places has anything for the rare fields.
        if !(existing.is_empty() && targets.is_empty() && backtick_names.is_empty()) {
            decl.set_rare(DeclRare {
                existing,
                targets,
                backtick_names,
                ..DeclRare::default()
            });
        }

        match self.tok() {
            Tok::Punct(P::ColonColon) => {
                decl.kind = DeclKind::Const;

                if let Some(value) = self.defer_value_in_text(&decl) {
                    decl.value = DeclValue::deferred(value);
                } else {
                    self.bump();

                    if self.at_directive("import") {
                        return self.parse_import(decl.names.first().copied(), start);
                    }

                    match self.defer_value(&decl) {
                        Some(value) => decl.value = DeclValue::deferred(value),
                        None => self.parse_decl_values(&mut decl)?,
                    }
                }
            }
            Tok::Punct(P::ColonEq) => {
                self.bump();
                self.parse_decl_values(&mut decl)?;
            }
            Tok::Punct(P::Eq) if !decl.existing().is_empty() => {
                self.bump();
                self.parse_decl_values(&mut decl)?;
            }
            _ => self.parse_typed_decl_rest(&mut decl)?,
        }

        self.parse_decl_suffix(&mut decl)?;
        decl.span = start.to(self.prev_span());

        // A value stepped over in the text has no tokens of its own to end the span.
        if let Some(value) = decl.value.span()
            && value.end > decl.span.end
        {
            decl.span.end = value.end;
        }

        decl.trim_rare();
        let span = decl.span;
        Ok(stmt(StmtKind::Decl(Arc::new(decl)), span))
    }

    /// Declared names, with the assigned-to-existing mask for mixed lists. `first_backtick` is
    /// whether a backtick came before the first name, which `parse_decl` has already eaten.
    fn parse_decl_names(&mut self, first_backtick: bool) -> PResult<DeclNames> {
        if self.at_kw("operator") && self.operator_end(1).is_some() {
            let start = self.bump();
            let mut text = String::new();

            while !self.at(P::ColonColon) {
                if let Tok::Punct(p) = self.tok() {
                    text.push_str(p.text());
                }

                self.bump();
            }

            let name = Ident {
                name: Sym::intern(&format!("operator{text}")),
                span: start.to(self.prev_span()),
            };

            self.pending_operator = Some(text.into());

            return Ok(DeclNames {
                names: Few::one(name),
                existing: Vec::new(),
                targets: Vec::new(),
                backticks: Vec::new(),
            });
        }

        // `existing` and `backticks` hold one entry per name, but stay empty (no allocation for
        // the usual single plain name) until some name needs an entry that is not the default.
        let (mut names, mut existing, mut backticks) = (Few::new(), Vec::new(), Vec::new());
        let mut targets: Vec<Option<Expr>> = Vec::new();
        let (mut any_assigned, mut any_declared_marker) = (false, false);

        loop {
            // `` status, `it := next() ``: a later name may go to the macro caller's scope.
            if !names.is_empty() && self.eat(P::Backtick) {
                backticks.resize(names.len(), false);
                backticks.push(true);
            }

            if let Tok::Ident(root) = *self.tok()
                && matches!(
                    self.tok_at(1),
                    Tok::Punct(P::Dot | P::DotStar | P::LBracket)
                )
            {
                // `ok:, t.str = f()`: an existing place; its `names` entry is the root variable.
                let place = self.parse_postfix(false)?;

                names.push(Ident {
                    name: root,
                    span: place.span,
                });
                targets.resize(names.len() - 1, None);
                targets.push(Some(place));
            } else {
                names.push(self.ident("as declaration name")?);
            }

            let assigned = matches!(self.tok(), Tok::Punct(P::Eq))
                && matches!(self.tok_at(1), Tok::Punct(P::Comma | P::ColonEq));
            let declared = matches!(self.tok(), Tok::Punct(P::Colon))
                && matches!(self.tok_at(1), Tok::Punct(P::Comma));

            if assigned || declared {
                self.bump();
            }

            any_assigned |= assigned;
            any_declared_marker |= declared;

            // In `a:, b = f()` the unmarked names are the existing variables.
            if assigned || declared {
                existing.resize(names.len() - 1, (false, false));
                existing.push((assigned, declared));
            }

            if !self.eat(P::Comma) {
                break;
            }
        }

        if !existing.is_empty() {
            existing.resize(names.len(), (false, false));
        }

        if !backticks.is_empty() {
            backticks.resize(names.len(), false);
        }

        // `a:` only matters in an assignment (`a:, b = f()`); in a declaration such as
        // `ok, shader:, time := f()` every name is declared anyway.
        let assignment = matches!(self.tok(), Tok::Punct(P::Eq));
        let existing = if any_declared_marker && assignment {
            existing
                .into_iter()
                .map(|(_, declared)| !declared)
                .collect()
        } else if any_assigned {
            existing.into_iter().map(|(assigned, _)| assigned).collect()
        } else {
            Vec::new()
        };

        for (i, name) in names.iter().enumerate() {
            let place = targets.get(i).is_some_and(Option::is_some);

            if !place && !existing.get(i).copied().unwrap_or(false) {
                let backticked = if i == 0 {
                    first_backtick
                } else {
                    backticks.get(i).copied().unwrap_or(false)
                };

                self.reject_keyword_name(*name, backticked)?;
            }
        }

        if !targets.is_empty() {
            targets.resize(names.len(), None);
            let assigned = |i: usize| existing.get(i).copied().unwrap_or(false);

            if let Some(place) = targets
                .iter()
                .enumerate()
                .find_map(|(i, t)| t.as_ref().filter(|_| !assigned(i)))
            {
                return Err(Diagnostic::new(Code::ParseOnlyNameDeclared,
                    place.span,
                    "only a name can be declared, not a member, index or dereference",
                )
                .with_help(
                    "mark the new names with `:` and leave the place unmarked to assign to it: `ok:, t.x = f();`",
                ));
            }
        }

        // A list that grew by pushes is collected again for its exact size.
        if names.len() > 2 {
            names = names.iter().copied().collect();
        }

        Ok(DeclNames {
            names,
            existing,
            targets,
            backticks,
        })
    }

    /// After the names: `: T`, `: T = v`, `: T : v`, `: = v`.
    fn parse_typed_decl_rest(&mut self, decl: &mut Decl) -> PResult<()> {
        self.expect(P::Colon, "after the declaration name")?;

        if !matches!(self.tok(), Tok::Punct(P::Eq | P::Colon)) {
            decl.ty = Some(self.parse_param_type()?);
        }

        self.parse_decl_suffix(decl)?;

        if self.eat(P::Eq) {
            self.parse_decl_values(decl)?;
        } else if self.eat(P::Colon) {
            decl.kind = DeclKind::Const;
            self.parse_decl_values(decl)?;
        }

        Ok(())
    }

    /// One value, or several for `a, b := 1, 2;`.
    fn parse_decl_values(&mut self, decl: &mut Decl) -> PResult<()> {
        if let Some(value) = self.defer_initializer(decl) {
            decl.value = DeclValue::deferred(value);
            return Ok(());
        }

        decl.value = self.parse_decl_value(decl.kind)?.into();

        while decl.names.len() > 1 && self.eat(P::Comma) {
            let comma = self.prev_span();

            decl.rare_mut().extra_values.push(self.parse_expr()?);

            if self.code_in_args && decl.rare_mut().extra_values.len() == 1 {
                self.note_lenient(
                    crate::diagnostics::Code::MultiValueInCodeArgument,
                    comma.to(self.prev_span()),
                );
            }
        }

        Ok(())
    }

    /// The first value of a declaration of `kind`.
    pub(super) fn parse_decl_value(&mut self, kind: DeclKind) -> PResult<Expr> {
        let value = self.parse_expr()?;

        // `F :: (s32) -> s32;` names a procedure type without `#type`. An `#entry_point`
        // header with no body declares the procedure the program starts in.
        if kind == DeclKind::Const
            && let ExprKind::ProcType(header) = &value.kind
            && !header
                .flags
                .other
                .iter()
                .any(|f| f.name.as_str() == "entry_point")
        {
            self.note_lenient(crate::diagnostics::Code::BareProcedureType, value.span);
        }

        Ok(value)
    }

    /// Whether the flag here belongs to the declaration after it on the line: `decl` ended with
    /// its body's `}`, which needs no `;`, as in `S :: struct { .. } #no_reset x: int;`.
    fn at_flag_of_next_declaration(&mut self, decl: &Decl) -> bool {
        if decl.kind != DeclKind::Const
            || !matches!(self.directive_at(0), Some("no_reset" | "program_export"))
            || !self.src[..self.prev_span().end as usize].ends_with('}')
        {
            return false;
        }

        self.ensure(2);

        // `#program_export "name"` has the name to export between.
        let next = if matches!(self.tok_at(1), Tok::Str(_)) {
            2
        } else {
            1
        };

        !self.token_at(next).newline_before && self.decl_ahead(next)
    }

    /// Trailing `#align N`, flags such as `#no_reset`, and `@notes`.
    fn parse_decl_suffix(&mut self, decl: &mut Decl) -> PResult<()> {
        loop {
            if self.at_flag_of_next_declaration(decl) {
                return Ok(());
            }

            match self.tok() {
                Tok::Note(_) => decl.notes.extend(self.parse_notes()),
                // A directive on the next line starts the next statement.
                Tok::Directive(_) if self.newline_before() => return Ok(()),
                Tok::Directive(name) if name.as_str() == "align" => {
                    let start = self.bump();

                    decl.rare_mut().align = Some(self.parse_unary()?);

                    // A constant has no storage to align: `S :: struct { .. } #align 64;`.
                    if decl.kind == DeclKind::Const {
                        self.note_lenient(
                            crate::diagnostics::Code::StructAlign,
                            start.to(self.prev_span()),
                        );
                    }
                }
                Tok::Directive(name) if name.as_str() == "elsewhere" => {
                    decl.rare_mut().flags.push(Ident {
                        name: *name,
                        span: self.span(),
                    });
                    self.bump();
                    decl.rare_mut().foreign =
                        Some(self.parse_elsewhere_library()?.unwrap_or(Foreign {
                            library: None,
                            name: ForeignName::Default,
                        }));
                }
                Tok::Directive(name) if name.as_str() == "type_info_none" => {
                    // A struct or procedure header reads its own; here it would be dropped.
                    return Err(self
                        .error(
                            crate::diagnostics::Code::TypeInfoNonePlacement,
                            "`#type_info_none` goes on a struct or a procedure, not on a variable or a member",
                        ));
                }
                Tok::Directive(name) if DECL_FLAGS.contains(&name.as_str()) => {
                    let name = *name;

                    decl.rare_mut().flags.push(Ident {
                        name,
                        span: self.span(),
                    });
                    self.bump();

                    // The flag's own text: the message, or the name to export.
                    let Tok::Str(text) = *self.tok() else {
                        continue;
                    };
                    let text = Some(self.lits.str(text).clone());

                    match name.as_str() {
                        "deprecated" => decl.rare_mut().deprecated_message = text,
                        "program_export" if decl.kind == DeclKind::Var => {
                            decl.rare_mut().export_name = text;
                        }
                        _ => continue,
                    }

                    self.bump();
                }
                _ => return Ok(()),
            }
        }
    }

    /// Optional `lib ["symbol"]` after `#elsewhere`.
    pub(super) fn parse_elsewhere_library(&mut self) -> PResult<Option<Foreign>> {
        if !matches!(self.tok(), Tok::Ident(_)) || self.newline_before() {
            return Ok(None);
        }

        let library = Some(self.ident("after `#elsewhere`")?);
        let name = self.parse_foreign_symbol();

        Ok(Some(Foreign {
            library,
            name,
        }))
    }

    /// Optional string literal naming the foreign symbol.
    pub(super) fn parse_foreign_symbol(&mut self) -> ForeignName {
        match self.tok() {
            Tok::Str(s) => {
                let name = String::from_utf8_lossy(self.lits.str(*s)).into_owned();

                self.bump();
                ForeignName::Named(name.into())
            }
            _ => ForeignName::Default,
        }
    }
}
