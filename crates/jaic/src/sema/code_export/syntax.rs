//! Exporting type instantiations, lists, filters and literals.
use super::Exporter;
use super::constants::node;
use super::flags::{inst_flags, node_flags, value_flags};
use crate::builtin_keys::SyntaxKey;
use crate::records::{Field, FieldRef, Item, Record, RecordTag};
use crate::sema::{Span, TypeId, ast, procs};
use crate::types::TypeKind;

impl Exporter<'_> {
    /// A `Code_Type_Instantiation` for a type expression, with its resolved type when it has one.
    pub(super) fn type_inst(&mut self, expr: &ast::Expr) -> i64 {
        let mut rec = self.node(
            RecordTag::CodeTypeInstantiation,
            node::TYPE_INSTANTIATION,
            expr.span,
        );

        if !procs::has_poly(expr)
            && let Some(t) = self.eval_type(expr)
        {
            let result = self.ty(t);

            rec.ptr("result", result);
            rec.ptr("type", result);
        }

        match &expr.kind {
            ast::ExprKind::ArrayType {
                size,
                elem,
            } => {
                let elem = self.type_inst(elem);

                rec.ptr("array_element_type", elem);

                match size {
                    ast::ArraySize::Fixed(size) => {
                        let size = self.expr(size);

                        rec.ptr("array_dimension", size);
                    }
                    ast::ArraySize::View => {
                        rec.int("inst_flags", inst_flags::ARRAY_VIEW);
                    }
                    ast::ArraySize::Resizable => {
                        rec.int("inst_flags", inst_flags::RESIZABLE);
                    }
                }
            }
            ast::ExprKind::Unary(ast::UnOp::Star, pointee) => {
                let pointee = self.type_inst(pointee);

                rec.ptr("pointer_to", pointee);
            }
            ast::ExprKind::ProcType(header) => {
                let lit = ast::ProcLit::new(header.clone(), None);
                let value = self.proc_type(&lit, expr.span);

                rec.ptr("type_valued_expression", value)
                    .int("inst_flags", inst_flags::TYPE_OF_PROCEDURE);
            }
            // A `#from` list has no field in a `Code_Type_Instantiation`; the node keeps the rest.
            ast::ExprKind::TypeDirective {
                modifier,
                ty,
                ..
            } => {
                let value = self.type_inst(ty);

                rec.ptr("type_directive_target", value).int(
                    "inst_flags",
                    match modifier {
                        ast::TypeModifier::Plain => inst_flags::TYPE_DIRECTIVE,
                        ast::TypeModifier::Distinct => inst_flags::TYPE_DIRECTIVE_DISTINCT,
                        ast::TypeModifier::Isa => inst_flags::TYPE_DIRECTIVE_ISA,
                    },
                );
            }
            _ => {
                let value = self.expr(expr);

                rec.ptr("type_valued_expression", value);

                // `$T/Base` and `$T/interface Base` say what `T` must implement.
                if let ast::ExprKind::PolyRestricted {
                    interface, ..
                } = expr.kind
                    && let Some(FieldRef::Ref(restriction)) =
                        self.r.field(value, "polymorph_restriction")
                {
                    rec.ptr("must_implement", restriction);

                    if interface {
                        rec.int("inst_flags", inst_flags::INTERFACE);
                    }
                }
            }
        }

        self.add(rec)
    }

    pub(super) fn comma_values(&mut self, values: &[ast::Expr], span: Span) -> i64 {
        let nodes = values
            .iter()
            .map(|value| self.expr(value))
            .collect::<Vec<_>>();
        self.node_list(&nodes, span)
    }

    pub(super) fn node_list(&mut self, nodes: &[i64], span: Span) -> i64 {
        if nodes.len() <= 1 {
            return nodes.first().copied().unwrap_or(0);
        }

        let arguments: Vec<_> = nodes
            .iter()
            .map(|&node| {
                let mut arg = Record::new(RecordTag::CodeCommaSeparatedArgument);

                arg.ptr("node", node).int("modifier", 0);
                self.r.add(arg)
            })
            .collect();
        let mut rec = self.node(
            RecordTag::CodeCommaSeparatedArguments,
            node::COMMA_SEPARATED_ARGUMENTS,
            span,
        );

        rec.refs("arguments", arguments);
        self.add(rec)
    }

    pub(super) fn syntax_block(&mut self, block: &ast::Block) -> i64 {
        let id = self.block(&block.stmts, 1, block.span);

        self.r
            .get_mut(id)
            .unwrap()
            .int("block_flags", i64::from(block.checks_off.bits()));
        id
    }

    pub(super) fn modify_syntax(&mut self, blocks: &[ast::Block]) -> Vec<i64> {
        blocks
            .iter()
            .map(|block| {
                let body = self.syntax_block(block);
                let mut rec = self.node(
                    RecordTag::CodeDirectiveModify,
                    node::DIRECTIVE_MODIFY,
                    block.span,
                );

                rec.ptr("block", body);
                self.add(rec)
            })
            .collect()
    }

    /// The code an `#insert` of `value` expands to, when it is known without running anything:
    /// the `#code` written there, or the code a macro's parameter stands for at the call.
    fn insert_expansion(&self, value: &ast::Expr, exported: i64) -> i64 {
        match &value.kind {
            ast::ExprKind::Ident(name) => self
                .code_args
                .iter()
                .rev()
                .find(|(arg, _)| arg == name)
                .map_or(0, |&(_, code)| code),
            ast::ExprKind::Code(..) => match self.r.field(exported, "expression") {
                Some(FieldRef::Ref(inner)) => inner,
                _ => 0,
            },
            _ => 0,
        }
    }

    pub(super) fn insert_syntax(
        &mut self,
        value: &ast::Expr,
        scope: Option<&ast::Expr>,
        replacements: &[ast::Arg],
        flags: &[ast::Ident],
        span: Span,
    ) -> Record {
        let exported = self.expr(value);
        let expansion = self.insert_expansion(value, exported);
        let value = exported;
        let scope = self.opt_expr(scope);
        let mut rec = self.node(RecordTag::CodeDirectiveInsert, node::DIRECTIVE_INSERT, span);

        rec.ptr("expression", value)
            .ptr("expansion", expansion)
            .int(
                "is_internal",
                flags.iter().any(|flag| flag.name.as_str() == "internal") as i64,
            )
            .ptr("scope_redirection", scope)
            .str(
                SyntaxKey::Flags,
                flags
                    .iter()
                    .map(|flag| format!(",{}", flag.name))
                    .collect::<String>()
                    .as_bytes(),
            );

        for replacement in replacements {
            let Some(name) = replacement.name else {
                rec.int(SyntaxKey::Incomplete, 1);
                continue;
            };
            let field = match name.name.as_str() {
                "break" => "break_replacement",
                "continue" => "continue_replacement",
                "remove" => "remove_replacement",
                _ => {
                    rec.int(SyntaxKey::Incomplete, 1);
                    continue;
                }
            };
            let value = self.expr(&replacement.value);

            rec.ptr(field, value);
        }

        rec
    }

    pub(super) fn opt_expr(&mut self, e: Option<&ast::Expr>) -> i64 {
        e.map_or(0, |e| self.expr(e))
    }

    pub(super) fn literal(&mut self, span: Span, value_type: i64) -> Record {
        let mut rec = self.node(RecordTag::CodeLiteral, node::LITERAL, span);

        rec.int("value_type", value_type);
        rec
    }

    /// `Code_Using.filter_type` and the expression of a computed filter.
    pub(super) fn using_filter(&mut self, filter: &ast::UsingFilter) -> (i64, i64) {
        use ast::{UsingFilter, UsingFilterKind};

        match filter {
            UsingFilter::None | UsingFilter::NoParameters => (0, 0),
            // Static name-list/map expression shapes are not established by the
            // reviewed public record contract. Preserve their category without
            // fabricating a replacement expression that looks reference-derived.
            UsingFilter::Only(_) => (1, 0),
            UsingFilter::Except(_) => (2, 0),
            UsingFilter::Map(_) => (3, 0),
            UsingFilter::Computed {
                kind,
                expr,
            } => {
                let kind = match kind {
                    UsingFilterKind::Only => 1,
                    UsingFilterKind::Except => 2,
                    UsingFilterKind::Map => 3,
                };
                (kind, self.expr(expr))
            }
        }
    }

    /// Sets the members of a `Code_Using` that say what its filter lets through, and returns
    /// the filter's public kind and expression.
    pub(super) fn using_fields(&mut self, rec: &mut Record, filter: &ast::UsingFilter) {
        let (filter_type, filter_expression) = self.using_filter(filter);

        rec.int("filter_type", filter_type)
            .ptr("filter_expression", filter_expression)
            .int(
                "no_parameters",
                i64::from(matches!(filter, ast::UsingFilter::NoParameters)),
            )
            .str(SyntaxKey::Filter, Self::filter_syntax(filter).as_bytes())
            .int(
                SyntaxKey::StaticFilter,
                if filter_expression == 0 {
                    filter_type
                } else {
                    0
                },
            )
            .str(
                SyntaxKey::FilterArguments,
                Self::filter_arguments(filter).as_bytes(),
            );
    }

    pub(super) fn filter_syntax(filter: &ast::UsingFilter) -> String {
        let kind = match filter {
            ast::UsingFilter::Only(_) => "only",
            ast::UsingFilter::Except(_) => "except",
            ast::UsingFilter::Map(_) => "map",
            ast::UsingFilter::NoParameters => return ",no_parameters".to_owned(),
            _ => return String::new(),
        };
        format!(",{kind}({})", Self::filter_arguments(filter))
    }

    /// Canonical static arguments, separate from the editable public filter category.
    pub(super) fn filter_arguments(filter: &ast::UsingFilter) -> String {
        match filter {
            ast::UsingFilter::Only(names) | ast::UsingFilter::Except(names) => names
                .iter()
                .map(|name| name.name.to_string())
                .collect::<Vec<_>>()
                .join(", "),
            ast::UsingFilter::Map(pairs) => pairs
                .iter()
                .map(|(a, b)| format!("{}={}", a.name, b.name))
                .collect::<Vec<_>>()
                .join(", "),
            _ => String::new(),
        }
    }

    pub(super) fn literal_number_flags(
        &self,
        span: Span,
        float: Option<f64>,
        negative: bool,
    ) -> i64 {
        let text = self.c.as_ref().map_or("", |c| c.src.sources.snippet(span));
        let spelling = text.trim_start_matches('-').trim_start();
        let mut flags = value_flags::IS_A_NUMBER
            | if negative {
                value_flags::MINUS_SIGN
            } else {
                0
            };

        if spelling.starts_with("0x")
            || spelling.starts_with("0X")
            || spelling.starts_with("0h")
            || spelling.starts_with("0H")
        {
            flags |= value_flags::HEX;
        }

        if spelling.starts_with("0b") || spelling.starts_with("0B") {
            flags |= value_flags::BINARY;
        }

        if let Some(value) = float {
            flags |= value_flags::FLOAT;
            let precision = crate::lexer::float_literal_precision(spelling, value);

            if precision != crate::lexer::FloatLiteralPrecision::Float32 {
                flags |= value_flags::DEFAULTS_TO_FLOAT64;
            }

            if precision == crate::lexer::FloatLiteralPrecision::Float64 {
                flags |= value_flags::REQUIRES_FLOAT64;
            }
        }

        flags
    }

    /// Quoted code and a parameter's default may have had no checking pass. Check standalone
    /// expressions in their captured scope, without executing #run/#insert or borrowing another
    /// code's facts. A polymorph's `#modify` still runs, so a call whose return type it picks
    /// has that type.
    fn check_unchecked_expression(&mut self, e: &ast::Expr) {
        let code = self.code.filter(|_| self.procedure.is_none());

        if code.is_none() && !self.in_default {
            return;
        }

        use ast::ExprKind as E;

        if !matches!(
            e.kind,
            E::Ident(_)
                | E::Int(..)
                | E::Char(_)
                | E::Float(..)
                | E::Str(_)
                | E::Bool(_)
                | E::Null
                | E::Context
                | E::Binary(..)
                | E::Unary(..)
                | E::Member(..)
                | E::InferredMember(_)
                | E::Index(..)
                | E::Cast { .. }
                | E::Call { .. }
        ) {
            return;
        }

        let mut safe = true;

        ast::walk::walk_node(e.into(), &mut Vec::new(), &mut |node, _| {
            if let Some(e) = node.expr()
                && (matches!(e.kind, E::Run { .. } | E::Insert(..))
                    || matches!(e.kind, E::Ident(name) if self.locals.iter().any(|(n,_)| *n==name)))
            {
                safe = false;
            }

            safe
        });

        if !safe {
            return;
        }

        let place = self.place();
        let Some(c) = self.c.as_deref_mut() else {
            return;
        };

        if code.is_some() && place.is_some_and(|place| c.meta.typed.ty(place, e.id).is_some()) {
            return;
        }

        // `#caller_location` is only valid where the call supplies it, not when checked here.
        if matches!(e.kind, E::CallerLocation) {
            return;
        }

        let mut f = c.scratch_ctx(self.scope);

        f.expression_code = code;
        f.typed = place;
        let scope = self.scope;
        let quoted = std::mem::replace(&mut c.ed.quoted_probe, true);
        let _ = c.probing_types(|c| c.check_expr(&mut f, scope, e, None));

        c.ed.quoted_probe = quoted;
    }

    pub(super) fn expr(&mut self, e: &ast::Expr) -> i64 {
        self.check_unchecked_expression(e);
        let id = self.expr_inner(e);

        if e.parenthesized()
            && let Some(node) = self.r.get_mut(id)
        {
            let flags = match node.field("node_flags") {
                Some(FieldRef::Int(flags)) => flags,
                _ => 0,
            };

            node.int("node_flags", flags | node_flags::IS_PARENTHESIZED);
        }

        if !self.wants_types() {
            return id;
        }

        // Use the result of actual checking in the correct instance/scope, not
        // another check in the global scope (which loses locals and overloads).
        let checked = match self.typed_type(e.id) {
            // A default that is a number has its parameter's type, whatever the literal
            // checked to by itself.
            _ if let Some(ty) = self.default_number_type(e) => Some(Some(ty)),
            Some(Some(recorded)) => self.recorded_type(recorded).map(Some),
            Some(None) => Some(None),
            None => None,
        };
        let checked = checked.or_else(|| self.checked_default_type(e));

        if let Some(checked) = checked {
            // An ambiguous expansion must not inherit a guessed identifier/call type.
            let ty = checked.map_or(0, |ty| self.ty(ty));

            self.r
                .get_mut(id)
                .unwrap()
                .set("type", Field::Item(Item::Ref(ty)));
        }

        id
    }

    /// The parameter's type, when `e` is the number it defaults to and takes that type.
    fn default_number_type(&self, e: &ast::Expr) -> Option<TypeId> {
        let (literal, ty) = self.default_number.filter(|_| self.in_default)?;
        let c = self.c.as_deref()?;

        (literal == e.span
            && matches!(
                c.ty.types.kind(ty),
                TypeKind::Int { .. } | TypeKind::Float { .. }
            ))
        .then_some(ty)
    }

    /// The type of a node of a parameter's default, found by checking it in the header's scope.
    fn checked_default_type(&mut self, e: &ast::Expr) -> Option<Option<TypeId>> {
        // `#caller_location` is only valid where the call supplies it, not when checked here.
        if !self.in_default || matches!(e.kind, ast::ExprKind::CallerLocation) {
            return None;
        }

        let scope = self.scope;
        let c = self.c.as_deref_mut()?;
        let operand = c.probing_types(|c| c.check_expr_no_emit(scope, e)).ok()?;

        (operand.ty() != TypeId::COMPILE_TIME).then(|| Some(operand.ty()))
    }
}
