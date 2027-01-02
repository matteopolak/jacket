//! Exporting expressions.
use std::sync::Arc;

use jaic_syntax::ast::walk::{Node, body_extent};

use super::SHIFT_MARKED_AS_LOGICAL;
use super::constants::node;
use super::flags::{
    cast_flags as cast, code_flags, ident_flags, if_flags, return_flags, value_flags,
};
use super::{Exporter, bin_op};
use crate::builtin_keys::SyntaxKey;
use crate::records::{Field, FieldRef, Item, Record, RecordTag, Records};
use crate::sema::typed::Recorded;
use crate::sema::{Span, Sym, ast};

impl Exporter<'_> {
    pub(super) fn expr_inner(&mut self, e: &ast::Expr) -> i64 {
        use ast::ExprKind as E;
        let span = body_extent(Node::Expr(e));
        let rec = match &e.kind {
            E::Int(..)
            | E::Char(..)
            | E::Float(..)
            | E::Str(..)
            | E::Bool(..)
            | E::Null
            | E::Uninit
            | E::Context
            | E::PolyVar {
                ..
            }
            | E::PolyRestricted {
                ..
            } => match self.expr_literal_record(e) {
                Ok(rec) => rec,
                Err(id) => return id,
            },
            E::Binary(..)
            | E::Unary(..)
            | E::Member(..)
            | E::InferredMember(..)
            | E::Index(..)
            | E::Call {
                ..
            }
            | E::Cast {
                ..
            }
            | E::Ifx {
                ..
            }
            | E::StructLit {
                ..
            }
            | E::ArrayLit {
                ..
            }
            | E::ArrayType {
                ..
            }
            | E::ProcType(..)
            | E::TypeDirective {
                ..
            }
            | E::Proc(..)
            | E::Lambda {
                ..
            }
            | E::Block(..)
            | E::Struct(..)
            | E::Enum(..) => match self.expr_operator_record(e) {
                Ok(rec) => rec,
                Err(id) => return id,
            },
            E::Run {
                ..
            }
            | E::Code(..)
            | E::Insert(..)
            | E::Location(..)
            | E::CallerLocation
            | E::Backtick(..)
            | E::Exists(..)
            | E::This
            | E::CompileTime
            | E::Bytes(..)
            | E::UnknownDirective(..)
            | E::ProcedureOfCall(..)
            | E::ProcedureName(..)
            | E::Bake {
                ..
            }
            | E::Asm(..)
            | E::CallerCode
            | E::ScopeValue(_)
            | E::File
            | E::Filepath
            | E::Line => match self.expr_directive_record(e) {
                Ok(rec) => rec,
                Err(id) => return id,
            },
            E::Assign {
                op,
                target,
                value,
            } => {
                return self.assign_record(
                    *op,
                    std::slice::from_ref(&**target),
                    std::slice::from_ref(&**value),
                    span,
                );
            }
            E::Ident(name) => return self.ident(*name, Some(e.id), span),
        };

        self.add(rec)
    }

    fn expr_literal_record(&mut self, e: &ast::Expr) -> std::result::Result<Record, i64> {
        use ast::ExprKind as E;
        let span = body_extent(Node::Expr(e));

        Ok(match &e.kind {
            E::Int(v, ..) => {
                let mut rec = self.literal(span, 1);

                rec.int("_s64", v.get() as i64)
                    .int("value_flags", self.literal_number_flags(span, None, false));
                rec
            }
            E::Char(v) => {
                let mut rec = self.literal(span, 1);

                rec.int("_s64", *v as i64)
                    .int("value_flags", value_flags::IS_A_NUMBER);
                rec
            }
            E::Float(v, ..) => {
                let mut rec = self.literal(span, 1);

                rec.int("_float64", v.value().to_bits() as i64).int(
                    "value_flags",
                    self.literal_number_flags(span, Some(v.value()), false),
                );
                rec
            }
            E::Str(s) => {
                let mut rec = self.literal(span, 2);

                rec.str("_string", s);
                rec
            }
            E::Bool(b) => {
                let mut rec = self.literal(span, 3);

                rec.int("_s64", *b as i64);
                rec
            }
            E::Null => {
                let mut info = Record::new(RecordTag::CodePointerLiteralInfo);

                info.int("pointer_literal_type", 2);
                let info = self.r.add(info);
                let mut rec = self.literal(span, 8);

                rec.ptr("pointer_literal_info", info);
                rec
            }
            E::Uninit => self.literal(span, 0),
            E::Context => self.node(RecordTag::CodeContext, node::CONTEXT, span),
            // `$T` and `$$x`: an identifier that defines a polymorphic variable. The marks of the
            // baked `$$` form and of an `/interface` restriction are jaic extensions to the flags.
            E::PolyVar {
                name,
                baked,
            } => {
                let mut rec = self.node(RecordTag::CodeIdent, node::IDENT, span);

                rec.str("name", name.as_str().as_bytes()).int(
                    "flags",
                    ident_flags::DEFINES_POLYMORPH_VARIABLE
                        | if *baked {
                            ident_flags::DEFINES_BAKED_POLYMORPH_VARIABLE
                        } else {
                            0
                        },
                );
                rec.int(SyntaxKey::PolyBaked, i64::from(*baked));
                rec
            }
            E::PolyRestricted {
                name,
                restriction,
                interface,
            } => {
                let restriction = self.expr(restriction);
                let mut rec = self.node(RecordTag::CodeIdent, node::IDENT, span);

                rec.str("name", name.as_str().as_bytes())
                    .int(
                        "flags",
                        ident_flags::DEFINES_POLYMORPH_VARIABLE
                            | if *interface {
                                ident_flags::HAS_INTERFACE_RESTRICTION
                            } else {
                                0
                            },
                    )
                    .ptr("polymorph_restriction", restriction)
                    .ptr(SyntaxKey::Restriction, restriction)
                    .int(SyntaxKey::Interface, i64::from(*interface));
                rec
            }
            _ => unreachable!("dispatched only for this group's operations"),
        })
    }

    /// Gives an operand written as a member without its enum (`OS == .MACOS`) the type of the
    /// other operand when it has none: an operand that was never evaluated (the right of a `||`
    /// that already held) has no type of its own to read. Each operand is its expression and its
    /// record.
    fn type_inferred_operands(
        &mut self,
        op: ast::BinOp,
        left: (&ast::Expr, i64),
        right: (&ast::Expr, i64),
    ) {
        if !matches!(
            op,
            ast::BinOp::Eq
                | ast::BinOp::Ne
                | ast::BinOp::BitAnd
                | ast::BinOp::BitOr
                | ast::BinOp::BitXor
        ) {
            return;
        }

        for ((written, member), (_, sibling)) in [(left, right), (right, left)] {
            if !matches!(written.kind, ast::ExprKind::InferredMember(..))
                || !matches!(self.r.field(member, "type"), None | Some(FieldRef::Ref(0)))
            {
                continue;
            }

            if let Some(FieldRef::Ref(ty)) = self.r.field(sibling, "type")
                && ty != 0
                && let Some(record) = self.r.get_mut(member)
            {
                record.set("type", Field::Item(Item::Ref(ty)));
            }
        }
    }

    fn cast_record(
        &mut self,
        ty: Option<&ast::Expr>,
        value: &ast::Expr,
        (flags, form): (ast::CastFlags, ast::CastForm),
        span: crate::source::Span,
    ) -> Record {
        let target = ty.map_or(0, |t| self.type_inst(t));
        let value = self.expr(value);
        let cast_flags = (i64::from(ty.is_none()) * cast::IS_AUTO)
            | (i64::from(flags.no_check) * cast::NO_BOUNDS_CHECK)
            | (i64::from(flags.truncate) * cast::TRUNCATE)
            | (i64::from(flags.force) * cast::FORCE)
            | match form {
                ast::CastForm::Prefix => 0,
                ast::CastForm::Call => cast::HAS_FUNCTION_SYNTAX,
                ast::CastForm::Postfix => cast::HAS_POSTFIX_SYNTAX,
            };
        let mut rec = self.node(RecordTag::CodeCast, node::CAST, span);

        rec.ptr("target_type", target)
            .ptr("expression", value)
            .int("cast_flags", cast_flags);
        rec
    }

    fn expr_operator_record(&mut self, e: &ast::Expr) -> std::result::Result<Record, i64> {
        use ast::ExprKind as E;
        let span = body_extent(Node::Expr(e));

        Ok(match &e.kind {
            E::Binary(op, left, right) => {
                let (a, b) = (self.expr(left), self.expr(right));

                self.type_inferred_operands(*op, (left, a), (right, b));
                let mut rec = self.node(RecordTag::CodeBinaryOperator, node::BINARY_OPERATOR, span);

                rec.int("operator_type", bin_op(*op))
                    .ptr("left", a)
                    .ptr("right", b);

                if *op == ast::BinOp::ShrLogical {
                    rec.int("flags", SHIFT_MARKED_AS_LOGICAL);
                }

                rec
            }
            // Jai folds a negated number literal into one literal (`#code case -1` is a
            // Code_Literal whose `_s64` metaprograms overwrite).
            E::Unary(ast::UnOp::Neg, a) if matches!(a.kind, E::Int(..) | E::Float(..)) => {
                match &a.kind {
                    E::Int(v, ..) => {
                        let mut rec = self.literal(span, 1);

                        rec.int("_s64", (v.get() as i64).wrapping_neg())
                            .int("value_flags", self.literal_number_flags(span, None, true));
                        rec
                    }
                    E::Float(v, ..) => {
                        let mut rec = self.literal(span, 1);

                        rec.int("_float64", (-v.value()).to_bits() as i64).int(
                            "value_flags",
                            self.literal_number_flags(span, Some(-v.value()), true),
                        );
                        rec
                    }
                    _ => unreachable!(),
                }
            }
            E::Unary(op, a) => {
                let a = self.expr(a);
                let op = match op {
                    ast::UnOp::Neg => b'-' as i64,
                    ast::UnOp::Plus => b'+' as i64,
                    ast::UnOp::Not => b'!' as i64,
                    ast::UnOp::BitNot => b'~' as i64,
                    ast::UnOp::Star => b'*' as i64,
                    ast::UnOp::Deref => 169,
                };
                let mut rec = self.node(RecordTag::CodeUnaryOperator, node::UNARY_OPERATOR, span);

                rec.int("operator_type", op).ptr("subexpression", a);
                rec
            }
            E::Member(base, name) => {
                let (a, b) = (self.expr(base), self.member_ident(e.id, *name));
                let mut rec = self.node(RecordTag::CodeBinaryOperator, node::BINARY_OPERATOR, span);

                rec.int("operator_type", b'.' as i64)
                    .ptr("left", a)
                    .ptr("right", b);
                rec
            }
            E::InferredMember(name) => {
                let b = self.name_ident(name.name, name.span);
                let mut rec = self.node(RecordTag::CodeBinaryOperator, node::BINARY_OPERATOR, span);

                rec.int("operator_type", b'.' as i64).ptr("right", b);
                rec
            }
            E::Index(a, b) => {
                let (a, b) = (self.expr(a), self.expr(b));
                let mut rec = self.node(RecordTag::CodeBinaryOperator, node::BINARY_OPERATOR, span);

                rec.int("operator_type", 500).ptr("left", a).ptr("right", b);
                rec
            }
            E::Call {
                callee,
                args,
                hint,
            } => {
                // `f(x ,, allocator = a)`: what follows `,,` changes the context for the call
                // and is no argument of the procedure.
                let (changes, plain): (Vec<_>, Vec<_>) =
                    args.iter().cloned().partition(|arg| arg.context);
                let typed = self.typed_call(e.id);
                let resolved = match &typed {
                    Some((_, call)) => Some(call.callee),
                    None => self.sole_callee(callee),
                };
                let overloads = self.call_overloads(callee);
                let callee = self.expr(callee);
                let (unsorted, written) = self.args(&plain);
                let sorted = self.sorted_arguments(typed.as_ref(), &written, span);
                let change_values: Vec<i64> = changes.iter().map(|a| self.expr(&a.value)).collect();
                let change_names = changes
                    .iter()
                    .map(|a| {
                        a.name
                            .map_or(String::new(), |n| n.name.as_str().to_string())
                    })
                    .collect::<Vec<_>>()
                    .join(",");
                let change_list = self.node_list(&change_values, span);
                let mut rec = self.node(RecordTag::CodeProcedureCall, node::PROCEDURE_CALL, span);

                rec.ptr("procedure_expression", callee)
                    .int(
                        SyntaxKey::CallHint,
                        match hint {
                            ast::CallHint::None => 0,
                            ast::CallHint::Inline => 1,
                            ast::CallHint::NoInline => 2,
                        },
                    )
                    .refs("arguments_unsorted", unsorted)
                    .refs("arguments_sorted", sorted.iter().copied());

                if !overloads.is_empty() {
                    rec.refs("overloads", overloads);
                }

                if !change_values.is_empty() {
                    rec.ptr(SyntaxKey::ContextArguments, change_list)
                        .str(SyntaxKey::ContextNames, change_names.as_bytes());
                }

                if let Some(p) = resolved {
                    let header = self.resolved_header(p);

                    rec.ptr("resolved_procedure_expression", header);

                    if self.c.as_deref().is_some_and(|c| c.proc(p).is_macro) {
                        let expansion = typed.as_ref().and_then(|(_, call)| call.expansion);
                        let block =
                            self.macro_expansion_block(p, header, &plain, &written, expansion, &[]);

                        rec.ptr("macro_expansion_block", block);
                    }

                    // The call's type: its first return.
                    let first = match self.r.item(header, "returns", Some(0)) {
                        Some(Item::Ref(ret)) => Some(ret),
                        _ => None,
                    };

                    if let Some(FieldRef::Ref(ty)) = first.and_then(|ret| self.r.field(ret, "type"))
                    {
                        rec.ptr("type", ty);
                    }
                }

                rec
            }
            E::Cast {
                ty,
                value,
                flags,
                form,
            } => self.cast_record(ty.as_deref(), value, (*flags, *form), span),
            E::Ifx {
                cond,
                then_value,
                else_value,
                is_static,
            } => {
                let cond = self.expr(cond);
                let then_block = then_value.as_deref().map_or(0, |v| self.expr_block(v));
                let else_block = else_value.as_deref().map_or(0, |v| self.expr_block(v));
                let mut rec = self.node(RecordTag::CodeIf, node::IF, span);

                rec.ptr("condition", cond)
                    .ptr("then_block", then_block)
                    .ptr("else_block", else_block)
                    .int(
                        "if_flags",
                        if_flags::IS_IFX | (i64::from(*is_static) * if_flags::IS_STATIC),
                    );
                rec
            }
            E::StructLit {
                ty,
                fields,
            } => {
                let ty = ty.as_ref().map_or(0, |t| self.type_inst(t));
                // `name = value` fields are `=` binary operators, as in Jai.
                let mut values = Vec::new();

                for field in fields {
                    let value = self.expr(&field.value);
                    let target = match (&field.name, &field.target) {
                        (Some(n), _) => self.name_ident(n.name, n.span),
                        (None, Some(t)) => self.expr(t),
                        (None, None) => {
                            values.push(value);
                            continue;
                        }
                    };
                    let mut rec = self.node(
                        RecordTag::CodeBinaryOperator,
                        node::BINARY_OPERATOR,
                        field
                            .name
                            .map_or(field.value.span, |n| n.span.to(field.value.span)),
                    );

                    rec.int("operator_type", i64::from(b'='))
                        .ptr("left", target)
                        .ptr("right", value);

                    // A field initializer has the type of the value it stores.
                    if let Some(FieldRef::Ref(ty)) = self.r.field(value, "type") {
                        rec.ptr("type", ty);
                    }

                    values.push(self.add(rec));
                }

                let mut info = Record::new(RecordTag::CodeStructLiteralInfo);

                info.ptr("type_expression", ty).refs("arguments", values);
                let info = self.r.add(info);
                let mut rec = self.literal(span, 7);

                rec.ptr("struct_literal_info", info);
                rec
            }
            E::ArrayLit {
                ty,
                elems,
            } => {
                let elem_ty = ty.as_ref().map_or(0, |t| self.type_inst(t));
                let elems: Vec<i64> = elems.iter().map(|e| self.expr(e)).collect();
                let mut info = Record::new(RecordTag::CodeArrayLiteralInfo);

                info.ptr("element_type", elem_ty)
                    .refs("array_members", elems)
                    .int("array_literal_flags", ty.is_none() as i64);
                let info = self.r.add(info);
                let mut rec = self.literal(span, 6);

                rec.ptr("array_literal_info", info);
                rec
            }
            E::ArrayType {
                ..
            }
            | E::ProcType(_)
            | E::TypeDirective {
                ..
            } => return Err(self.type_inst(e)),
            E::Proc(lit) => return Err(self.literal_proc(lit, &[], None, None, span)),
            E::Lambda {
                header,
                body,
            } => return Err(self.lambda(e.id, header, body, span)),
            E::Block(block) => return Err(self.syntax_block(block)),
            E::Struct(lit) => return Err(self.struct_lit(lit, None, Sym::intern(""), &[])),
            E::Enum(lit) => return Err(self.enum_lit(lit, None, &[])),
            _ => unreachable!("dispatched only for this group's operations"),
        })
    }

    fn expr_directive_record(&mut self, e: &ast::Expr) -> std::result::Result<Record, i64> {
        use ast::ExprKind as E;
        let span = body_extent(Node::Expr(e));

        Ok(match &e.kind {
            E::Run {
                body,
                flags,
            } => {
                let body = match &**body {
                    ast::RunBody::Expr(expr) => self.expr(expr),
                    ast::RunBody::Block(block) => self.syntax_block(block),
                };
                let mut rec = self.node(RecordTag::CodeDirectiveRun, node::DIRECTIVE_RUN, span);

                // A walk that follows only `procedure` still reaches the code that runs.
                rec.ptr("procedure", body)
                    .ptr(SyntaxKey::RunBody, body)
                    .str(
                        SyntaxKey::Flags,
                        flags
                            .iter()
                            .map(|flag| format!(",{}", flag.name))
                            .collect::<String>()
                            .as_bytes(),
                    );
                rec
            }
            E::Code(body, typed) => {
                let null = matches!(&**body, ast::CodeBody::Null(_));
                let expr = match &**body {
                    ast::CodeBody::Expr(e) | ast::CodeBody::Null(e) => self.expr(e),
                    ast::CodeBody::Stmt(stmt) => match self.stmt(stmt) {
                        Some(id) => id,
                        None => self.block(std::slice::from_ref(stmt), 1, stmt.span),
                    },
                    ast::CodeBody::Block(b) => self.block(&b.stmts, 1, b.span),
                };
                let mut rec = self.node(RecordTag::CodeDirectiveCode, node::DIRECTIVE_CODE, span);

                rec.ptr("expression", expr).int(
                    "code_flags",
                    if null {
                        code_flags::NULL
                    } else {
                        0
                    } | if *typed {
                        code_flags::TYPED
                    } else {
                        0
                    },
                );
                rec
            }
            E::Insert(boxed) => {
                let crate::ast::InsertExpr {
                    value,
                    scope,
                    replacements,
                    flags,
                } = &**boxed;
                self.insert_syntax(value, scope.as_ref(), replacements, flags, span)
            }
            E::Location(e) => {
                let e = self.opt_expr(e.as_deref());
                let mut rec = self.node(
                    RecordTag::CodeDirectiveLocation,
                    node::DIRECTIVE_LOCATION,
                    span,
                );

                rec.ptr("expression", e);
                rec
            }
            E::CallerLocation => {
                let mut rec = self.node(
                    RecordTag::CodeDirectiveLocation,
                    node::DIRECTIVE_LOCATION,
                    span,
                );

                rec.int("is_caller_location", 1);
                rec
            }
            E::Backtick(e) => {
                let id = self.expr(e);

                if matches!(e.kind, E::Ident(_))
                    && let Some(rec) = self.r.get_mut(id)
                {
                    rec.set(
                        "flags",
                        Field::Item(Item::Int(ident_flags::HAS_SCOPE_MODIFIER)),
                    );
                }

                return Err(id);
            }
            E::Exists(query, other) => {
                let query = self.expr(query);
                let other = other.as_ref().map_or(0, |other| self.expr(other));
                let mut rec =
                    self.node(RecordTag::CodeDirectiveExists, node::DIRECTIVE_EXISTS, span);

                rec.ptr("query_expression", query)
                    .ptr("sync_expression", other);
                rec
            }
            E::This => self.node(RecordTag::CodeNode, node::DIRECTIVE_THIS, span),
            E::CompileTime => self.node(RecordTag::CodeNode, node::DIRECTIVE_COMPILE_TIME, span),
            E::Bytes(e) => {
                let e = self.expr(e);
                let mut rec = self.node(RecordTag::CodeDirectiveBytes, node::DIRECTIVE_BYTES, span);

                rec.ptr("expression", e);
                rec
            }
            E::UnknownDirective(directive) => {
                let operand = self.opt_expr(directive.operand.as_ref());
                let mut rec = self.node(RecordTag::CodeNode, node::PLACEHOLDER, span);

                rec.str(
                    SyntaxKey::DirectiveName,
                    directive.name.name.as_str().as_bytes(),
                )
                .str(
                    SyntaxKey::Flags,
                    directive
                        .flags
                        .iter()
                        .map(|flag| format!(",{}", flag.name))
                        .collect::<String>()
                        .as_bytes(),
                )
                .ptr(SyntaxKey::DirectiveArgs, operand);
                rec
            }
            E::ScopeValue(which) => {
                use ast::ScopeValue as V;

                let (kind, operand) = match which {
                    V::Current => (0, 0),
                    V::Ident(name) => (1, self.name_ident(name.name, name.span)),
                    V::Parent(e) => (6, self.expr(e)),
                    V::Caller => (7, 0),
                    V::Make(e) => (8, self.expr(e)),
                };
                let mut rec = self.node(
                    RecordTag::CodeDirectiveGetScope,
                    node::DIRECTIVE_GET_SCOPE,
                    span,
                );

                rec.int("get_scope_type", kind).ptr("argument", operand);
                rec
            }
            E::ProcedureOfCall(call) => {
                let call = self.expr(call);
                let mut rec = self.node(RecordTag::CodeNode, node::PLACEHOLDER, span);

                rec.str(SyntaxKey::DirectiveName, b"procedure_of_call")
                    .ptr(SyntaxKey::DirectiveArgs, call);
                rec
            }
            E::ProcedureName(arg) => {
                let arg = self.opt_expr(arg.as_deref());
                let mut rec = self.node(
                    RecordTag::CodeDirectiveProcedureName,
                    node::DIRECTIVE_PROCEDURE_NAME,
                    span,
                );

                rec.ptr("argument", arg);
                rec
            }
            E::Bake {
                callee,
                args,
                kind,
            } => {
                let call = ast::Expr {
                    kind: E::Call {
                        callee: callee.clone(),
                        args: args.clone(),
                        hint: ast::CallHint::None,
                        // Nothing records a `#bake`, which takes one procedure only.
                    },
                    span,
                    parens: None,
                    id: crate::ast::AstId::fresh(),
                };
                let call = self.expr(&call);
                let mut rec = self.node(RecordTag::CodeDirectiveBake, node::DIRECTIVE_BAKE, span);

                let bake_type = match kind {
                    ast::BakeKind::Constants => 0,         // CONSTANTS_BAKE
                    ast::BakeKind::Arguments => 1,         // PARAMETER_VALUE_BAKE
                    ast::BakeKind::DynamicSpecialize => 2, // DYNAMIC_SPECIALIZE
                };

                rec.ptr("procedure_call", call).int("bake_type", bake_type);
                rec
            }
            E::Asm(block) => return Err(self.asm_syntax(block, span)),
            E::CallerCode => {
                let mut rec = self.node(
                    RecordTag::CodeDirectiveLocation,
                    node::DIRECTIVE_LOCATION,
                    span,
                );

                rec.int("is_caller_code", 1).int(SyntaxKey::CallerCode, 1);
                rec
            }
            // The location directives are constants of the file they sit in: exported as the
            // literal they evaluate to when the compiler's sources are at hand.
            E::File | E::Filepath | E::Line => {
                let sources = match &self.c {
                    Some(c) => &c.src.sources,
                    None => self
                        .sources
                        .as_ref()
                        .expect("an export has a compiler or sources"),
                };
                let src = sources.get(span.file);

                match &e.kind {
                    E::Line => {
                        let (line, _) = src.line_col(span.start);
                        let mut rec = self.literal(span, 1);

                        rec.int("_s64", line as i64)
                            .int("value_flags", value_flags::IS_A_NUMBER);
                        rec
                    }
                    kind => {
                        let text = if matches!(kind, E::File) {
                            crate::paths::program_path(&src.path.to_string())
                        } else {
                            src.path.to_path().parent().map_or_default(|p| {
                                format!("{}/", crate::paths::program_path(&p.display().to_string()))
                            })
                        };
                        let mut rec = self.literal(span, 2);

                        rec.str("_string", text.as_bytes());
                        rec
                    }
                }
            }
            _ => unreachable!("dispatched only for this group's operations"),
        })
    }

    /// The header of a quick lambda. One that checking made an instance of carries that
    /// instance's body, whose `return` value is also what the lambda is written back from.
    fn lambda(
        &mut self,
        node: ast::AstId,
        header: &Arc<ast::ProcHeader>,
        body: &ast::Expr,
        span: Span,
    ) -> i64 {
        let instance = if let Some(Some(Recorded::Procedure(p))) = self.typed_type(node) {
            Some(p)
        } else {
            None
        };
        let checked = instance.and_then(|p| {
            let block = self.c.as_deref()?.proc(p).lit.body()?.clone();

            Some((p, ast::ProcLit::new(header.clone(), Some(block))))
        });
        let id = if let Some((p, lit)) = &checked {
            self.literal_proc(lit, &[], None, Some(*p), span)
        } else {
            let lit = ast::ProcLit::new(header.clone(), None);

            self.proc(&lit, &[], None, span)
        };
        let written = match self.returned_by_quick_lambda(id) {
            Some(value) if !matches!(body.kind, ast::ExprKind::Block(_)) => value,
            _ => self.expr(body),
        };

        self.r
            .get_mut(id)
            .unwrap()
            .ptr(SyntaxKey::LambdaBody, written);
        id
    }

    /// The value record of the `return` that an expression lambda's body consists of, which is
    /// marked as the inserted one.
    fn returned_by_quick_lambda(&mut self, header: i64) -> Option<i64> {
        let reference = |r: &Records, record, field| match r.field(record, field) {
            Some(FieldRef::Ref(to)) if to != 0 => Some(to),
            _ => None,
        };
        let first = |r: &Records, record, field| match r.item(record, field, Some(0)) {
            Some(Item::Ref(to)) => Some(to),
            _ => None,
        };
        let body = reference(self.r, header, "body_or_null")?;
        let block = reference(self.r, body, "block")?;
        let statement = first(self.r, block, "statements")?;
        let argument = first(self.r, statement, "arguments_unsorted")?;
        let value = reference(self.r, argument, "expression")?;

        self.r.get_mut(statement)?.set(
            "return_flags",
            Field::Item(Item::Int(return_flags::AUTO_INSERTED_FOR_QUICK_LAMBDA)),
        );
        Some(value)
    }

    /// `Code_Argument` records and the argument values.
    pub(super) fn args(&mut self, args: &[ast::Arg]) -> (Vec<i64>, Vec<i64>) {
        let mut unsorted = Vec::new();
        let mut values = Vec::new();

        for arg in args {
            let value = self.expr(&arg.value);

            if arg.spread {
                let node = self.r.get_mut(value).unwrap();
                let flags = match node.field("node_flags") {
                    Some(FieldRef::Int(flags)) => flags,
                    _ => 0,
                };

                node.int("node_flags", flags | 1);
            }

            let name = arg.name.map_or(0, |n| self.name_ident(n.name, n.span));
            let mut rec = Record::new(RecordTag::CodeArgument);

            rec.ptr("expression", value).ptr("name", name);
            unsorted.push(self.r.add(rec));
            values.push(value);
        }

        (unsorted, values)
    }

    /// A block holding one expression (branches of `ifx`).
    fn expr_block(&mut self, e: &ast::Expr) -> i64 {
        let mark = self.open_blocks.len();
        let value = self.expr(e);
        let mut rec = self.node(RecordTag::CodeBlock, node::BLOCK, e.span);

        rec.int("block_type", 1).refs("statements", [value]);
        let id = self.add(rec);

        self.adopt_blocks(mark, id);
        id
    }
}
