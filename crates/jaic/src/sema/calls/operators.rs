//! Operator overloading: finding and calling `operator` procedures.

use super::lenient::Rewrite;
use super::{
    CallArg, CallSite, Compiler, Diagnostic, FnCtx, Operand, OwnType, ProcId, Result, ScopeId,
    Span, Sym, TypeId, TypeKind, Value, ast, err, ir, scope,
};
use crate::ast::ExprKind as E;
use crate::diagnostics::Code;
use crate::ide::Recorder;
use crate::sema::TypeState;
use crate::sema::binary::Binary;
use crate::sema::convert::Site;
use crate::sema::expr::{takes_context_type, takes_sibling_type};

/// One way to call the `operator` overloads of a binary operator.
struct OperatorAttempt {
    procs: Vec<ProcId>,
    args: Vec<CallArg>,
    /// `!=` through `==`: the result is negated.
    negate: bool,
    /// The operands of a `#symmetric` overload are exchanged.
    swapped: bool,
}

/// An already checked operand as a call argument.
pub(super) fn operand_arg(scope: ScopeId, span: Span, op: &Operand) -> CallArg {
    CallArg {
        name: None,
        spread: false,
        expr: None,
        op: Some(op.clone()),
        span,
        scope,
        written: None,
        own: OwnType::Unknown,
    }
}

/// What looking for an operator overload came to: the call it made, or nothing, with why each
/// candidate's `#modify` turned the operands down.
pub(in crate::sema) enum Overloaded {
    Called(Operand),
    Declined(Vec<String>),
}

impl Compiler {
    /// The overloads of `operator <text>` visible from `scope`. Operators obey ordinary
    /// visibility and filtered reexports; an operand type alias does not import the defining
    /// scope's overloads.
    pub(in crate::sema) fn operator_candidates(
        &mut self,
        scope: ScopeId,
        text: &str,
    ) -> Result<Vec<ProcId>> {
        self.operator_candidates_in(scope, text, false)
    }

    /// The overloads of `operator <text>` visible from `scope`. With `beside`, only those
    /// declared beside a type whose declaration `scope` is: a module-level overload counts if
    /// `scope`'s own module declares and exports it (not one it imports, nor one under
    /// `#scope_file` or `#scope_module`); a procedure's local overloads stay, as only code that
    /// sees them can name a type declared beside them.
    pub(in crate::sema) fn operator_candidates_in(
        &mut self,
        scope: ScopeId,
        text: &str,
        beside: bool,
    ) -> Result<Vec<ProcId>> {
        let name = Sym::intern(&format!("operator{text}"));
        let mut ids = self.lookup(scope, name)?;

        if beside {
            let module = self.scope(scope).module;

            ids.retain(|&id| {
                let e = self.entity(id);
                let declared = self.scope(e.scope);
                let module_level = matches!(
                    declared.kind,
                    scope::ScopeKind::Module | scope::ScopeKind::File | scope::ScopeKind::Root
                );

                !module_level || (declared.module == module && e.exported && !e.file_private)
            });
        }

        if ids.len() > 1 {
            self.check_identical_overloads(&ids)?;
        }

        let mut procs = Vec::new();

        for id in ids {
            let found = match self.resolve_entity(id)? {
                scope::Resolved::Proc(p)
                | scope::Resolved::Const {
                    value: Value::Proc(p),
                    ..
                } => vec![p],
                scope::Resolved::ProcSet(set) => set,
                _ => continue,
            };

            for p in found {
                if !procs.contains(&p) {
                    procs.push(p);
                }
            }
        }

        Ok(procs)
    }

    /// The operator written between the operands of `node`, without the blanks around it.
    fn operator_token(&self, node: Binary<'_>) -> Span {
        let (a, b) = (node.a.span, node.b.span);

        if a.end > b.start {
            return a;
        }

        let between = Span::new(a.file, a.end as usize, b.start as usize);
        let text = self.src.sources.snippet(between);
        let lead = text.len() - text.trim_start().len();
        let trail = text.len() - text.trim_end().len();

        Span::new(
            a.file,
            a.end as usize + lead,
            (b.start as usize)
                .saturating_sub(trail)
                .max(a.end as usize + lead),
        )
    }

    /// The operator written at `at` ran the overload `chosen`: remember that use of its declaration, so that
    /// `-emit_references` lists operator overloads by the code that reaches them as `a + b`.
    pub(in crate::sema) fn ide_note_operator_use(&mut self, at: Span, chosen: ProcId) {
        if self.ed.sketching() || at.end <= at.start || !self.ide_wants_pub(at.file) {
            return;
        }

        let (proc_span, proc_scope, name) = {
            let p = self.proc(chosen);

            (p.span, p.scope, p.name)
        };
        let Ok(ids) = self.lookup(proc_scope, name) else {
            return;
        };
        // The declaration of this overload is the last one of the set that starts before its body.
        let Some(decl) = ids
            .iter()
            .map(|&id| self.entity(id).span)
            .filter(|s| s.file == proc_span.file && s.start <= proc_span.start && s.end > s.start)
            .max_by_key(|s| s.start)
        else {
            return;
        };

        if let Some(ide) = self.ed.facts_mut() {
            let owner = ide.owner;

            ide.member_uses.insert(owner, (at, decl));
        }
    }

    /// The operator written at `at` ran the overload that `f` called last (the unary and index
    /// operators, which go through an ordinary call).
    pub(in crate::sema) fn ide_note_called_operator(&mut self, f: &FnCtx, at: Span) {
        if let Some(proc) = f.last_called {
            self.ide_note_operator_use(at, proc);
        }
    }

    /// Lint mode: the operator syntax at `span` in `scope` chose the overload `chosen`. When no
    /// `operator` of that name visible from `scope` is that overload, it was found only beside an
    /// operand's type.
    pub(in crate::sema) fn ide_note_operator_home(
        &mut self,
        scope: ScopeId,
        span: Span,
        chosen: ProcId,
    ) {
        if !self.ed.facts().is_some_and(|i| i.lint)
            || self.ed.sketching()
            || !self.ide_wants_pub(span.file)
        {
            return;
        }

        let name = self.proc(chosen).name;
        let Some(text) = name.as_str().strip_prefix("operator") else {
            return;
        };
        let Ok(visible) = self.operator_candidates(scope, text) else {
            return;
        };
        let lit = self.proc(chosen).lit.clone();

        if visible
            .iter()
            .any(|&p| p == chosen || std::sync::Arc::ptr_eq(&self.proc(p).lit, &lit))
        {
            return;
        }

        let operator = crate::intern::Sym::intern(text);
        let declared = self.scope(self.proc(chosen).scope).module;
        let module = self
            .namespace_aliases(scope)
            .into_iter()
            .find(|&(_, module)| {
                let module_scope = self.ns.modules[module.0 as usize].scope;

                self.lookup(module_scope, name)
                    .is_ok_and(|ids| !ids.is_empty())
            })
            .map(|(alias, _)| alias.as_str().to_string())
            .or_else(|| self.module_name(declared))
            .unwrap_or_else(|| self.ns.modules[declared.0 as usize].name.clone());
        let found = crate::ide::IdeOperatorHome {
            operator,
            arity: lit.header.params.len(),
            module,
        };

        if let Some(ide) = self.ed.facts_mut() {
            let owner = ide.owner;

            ide.operator_homes.record(owner, span, found, |_, _| {});
        }
    }

    /// The overloads of `operator <text>` for operands of types `tys`: those visible from
    /// `scope`, and those declared for importers beside each operand's struct type (for an
    /// instance of a polymorphic struct, beside the polymorphic struct). A generic procedure or
    /// macro so applies the operators of any type that ships them, whether or not its own module
    /// imports the type's module. One overload set: ranking and ambiguity cover all of them.
    pub(in crate::sema) fn operand_operator_candidates(
        &mut self,
        scope: ScopeId,
        text: &str,
        tys: &[TypeId],
    ) -> Result<Vec<ProcId>> {
        let mut procs = self.operator_candidates(scope, text)?;
        let mut homes: Vec<ScopeId> = Vec::new();

        for &ty in tys {
            let Some(home) = self.ty.struct_home_scope(ty) else {
                continue;
            };

            if homes.contains(&home) {
                continue;
            }

            homes.push(home);

            for p in self.operator_candidates_in(home, text, true)? {
                if !procs.contains(&p) {
                    procs.push(p);
                }
            }
        }

        Ok(procs)
    }

    /// The `text` index operators that take a base of struct type `target`, written as `written`
    /// (`target` or a pointer to it). Unrelated lexical operators do not hide built-in pointer
    /// indexing. A pointer also indexes its memory, so the operators declared beside the struct
    /// apply to a pointer only where the code imports the struct's module: generic code such as
    /// `array_add` that indexes a `*T` means the pointer, even when `T` has an index operator.
    pub(in crate::sema) fn index_operator_candidates(
        &mut self,
        scope: ScopeId,
        text: &str,
        written: TypeId,
        target: TypeId,
    ) -> Result<Vec<ProcId>> {
        let mut procs = self.operand_operator_candidates(scope, text, &[target])?;

        // Keep index/type/result validation in normal call binding once a receiver applies,
        // rather than swallowing an arbitrary call error.
        procs.retain(|&p| self.first_param_accepts(p, target));

        if !procs.is_empty()
            && self.ty.types.pointee(written).is_some()
            && !self.imports_home_module(scope, target)
        {
            let in_scope = self.operator_candidates(scope, text)?;

            procs.retain(|p| in_scope.contains(p));
        }

        Ok(procs)
    }

    /// Whether the code in `scope` is in the module that declares the struct `ty`, or imports it,
    /// under a name (`V :: #import "Vec"`) or not.
    fn imports_home_module(&mut self, scope: ScopeId, ty: TypeId) -> bool {
        let Some(home) = self.ty.struct_home_scope(ty) else {
            return true;
        };
        let here = self.ns.scopes[scope.0 as usize].module;
        let there = self.ns.scopes[home.0 as usize].module;

        here == there
            || self.imported_modules(here).contains(&there)
            || self
                .namespace_aliases(scope)
                .iter()
                .any(|&(_, module)| module == there)
    }

    /// A struct operand no `operator` overload takes stands for its `#as` member that is not a
    /// struct (`#as socket: s32`), so `a.handle == b.handle` compares the integers. The operands
    /// when one is converted, `None` otherwise.
    pub fn as_scalar_operands(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        op: ast::BinOp,
        lhs: &Operand,
        rhs: &Operand,
        span: Span,
    ) -> Result<Option<(Operand, Operand)>> {
        let is_struct = |s: &Self, t: TypeId| matches!(s.ty.types.kind(t), TypeKind::Struct(_));

        if !(is_struct(self, lhs.ty()) || is_struct(self, rhs.ty()))
            || matches!(lhs, Operand::Type(_) | Operand::Procs(_))
            || matches!(rhs, Operand::Type(_) | Operand::Procs(_))
        {
            return Ok(None);
        }

        let procs =
            self.operand_operator_candidates(scope, binop_text(op), &[lhs.ty(), rhs.ty()])?;
        let args = [operand_arg(scope, span, lhs), operand_arg(scope, span, rhs)];

        if self.any_accepts(&procs, &args, span) {
            return Ok(None);
        }

        let mut operands = Vec::new();

        for operand in [lhs, rhs] {
            let Some(base) = self.as_scalar_base(operand.ty()) else {
                operands.push(operand.clone());
                continue;
            };

            operands.push(self.convert(f, operand.clone(), base, Site::opaque(span))?);
        }

        let rhs = operands.pop().expect("two operands");
        let lhs = operands.pop().expect("two operands");

        if is_struct(self, lhs.ty()) || is_struct(self, rhs.ty()) {
            return Ok(None);
        }

        Ok(Some((lhs, rhs)))
    }

    /// The type of the first `#as` member of struct `ty`, looking through `#as` structs, that
    /// is not a struct.
    fn as_scalar_base(&mut self, ty: TypeId) -> Option<TypeId> {
        let s = self.ty.types.as_struct(ty)?;

        if self.layout_struct(s, Span::NONE).is_err() {
            return None;
        }

        let fields = self.ty.types.struct_info(s).fields.clone();
        let field = fields.iter().find(|field| field.as_)?;

        if self.ty.types.as_struct(field.ty).is_some() {
            return self.as_scalar_base(field.ty);
        }

        Some(field.ty)
    }

    pub(in crate::sema) fn try_binary_operator_overload(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        node: Binary<'_>,
        lhs: &Operand,
        rhs: &Operand,
        span: Span,
    ) -> Result<Overloaded> {
        let (lt, rt) = (lhs.ty(), rhs.ty());

        if !(self.ty.overloadable(lt) || self.ty.overloadable(rt))
            || matches!(lhs, Operand::Type(_))
        {
            return Ok(Overloaded::Declined(Vec::new()));
        }

        if (self.ty.types.is_pointer(lt) || matches!(self.ty.types.kind(lt), TypeKind::Enum(_)))
            && !matches!(self.ty.types.kind(rt), TypeKind::Struct(_))
        {
            return Ok(Overloaded::Declined(Vec::new()));
        }

        let args = vec![operand_arg(scope, span, lhs), operand_arg(scope, span, rhs)];
        let reports_failure = matches!(self.ty.types.kind(lt), TypeKind::Struct(_))
            || matches!(self.ty.types.kind(rt), TypeKind::Struct(_));

        self.call_operator(f, scope, node, args, reports_failure, span)
    }

    /// `.{...} op x` and `x op .{...}`: an operand with no type of its own next to a checked one
    /// takes the type its parameter has in the best `operator` overload for the pair, as the
    /// argument of a call does. The overloads are ranked with the other operand checked but not
    /// emitted; the operands are then checked for real, the literal as that type. `None` when
    /// there is no such operand or no overload takes the pair, and the operands are checked as
    /// for a builtin operator.
    pub(in crate::sema) fn overload_typed_operands(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        node: Binary<'_>,
        span: Span,
    ) -> Result<Option<(Operand, Operand)>> {
        let Binary {
            op,
            a,
            b,
            ..
        } = node;
        let (literal_first, literal, other) = if takes_context_type(a) && takes_sibling_type(a, b) {
            (true, a, b)
        } else if takes_context_type(b) && takes_sibling_type(b, a) {
            (false, b, a)
        } else {
            return Ok(None);
        };
        let mut scratch = self.scratch_ctx(scope);
        // An operand that fails here fails again, with its own message, as a builtin operand.
        let Ok(probe) = self.check_expr(&mut scratch, scope, other, None) else {
            return Ok(None);
        };

        // An inferred member next to an enum is that enum's member and uses the builtin
        // operator, so no module has to be searched (and loaded) for an overload: an `#if`
        // choosing a module's parameters may be what is being decided.
        if matches!(literal.kind, ast::ExprKind::InferredMember(_))
            && matches!(self.ty.types.kind(probe.ty()), TypeKind::Enum(_))
        {
            return Ok(None);
        }

        let tys = [probe.ty()];
        let any = !self
            .operand_operator_candidates(scope, binop_text(op), &tys)?
            .is_empty()
            || (op == ast::BinOp::Ne
                && !self
                    .operand_operator_candidates(scope, "==", &tys)?
                    .is_empty());

        if !any {
            return Ok(None);
        }

        let deferred = CallArg {
            name: None,
            spread: false,
            expr: Some(literal.clone()),
            op: None,
            span: literal.span,
            scope,
            written: None,
            own: OwnType::Unknown,
        };
        let checked = operand_arg(scope, span, &probe);
        let args = if literal_first {
            vec![deferred, checked]
        } else {
            vec![checked, deferred]
        };
        let attempts = self.operator_attempts(scope, op, &args)?;

        if attempts.is_empty() {
            return Ok(None);
        }

        if matches!(probe, Operand::Type(_)) {
            return err(
                Code::CallTypeCannotOperand,
                span,
                "a type cannot be an operand of an overloaded operator",
            );
        }

        let position = usize::from(!literal_first);
        let mut matched = false;
        let mut taken = None;

        for attempt in &attempts {
            let (best, _) = self.rank_candidates(&attempt.procs, &attempt.args, span);

            if best.is_empty() {
                continue;
            }

            matched = true;
            let (chosen, _) = self.choose_candidate(best, &attempt.args, span, scope)?;
            // The literal is at the other position when the operands are swapped.
            let at = if attempt.swapped {
                1 - position
            } else {
                position
            };

            taken = self.argument_param_type(&chosen, at, span)?;

            break;
        }

        // `.{...}` and `.[...]` build aggregates, which only an overload takes; `.NAME` may be
        // a member of an enum a builtin operator compares.
        if !matched && !matches!(literal.kind, E::InferredMember(_)) {
            let first = attempts.into_iter().next().expect("attempts is not empty");

            return self
                .call_procs(f, scope, &first.procs, first.args, CallSite::made_up(span))
                .map(|_| None);
        }

        let Some(ty) = taken else {
            return Ok(None);
        };
        let other = self.check_expr(f, scope, other, None)?;
        let literal = self.check_expr(f, scope, literal, Some(ty))?;

        Ok(Some(if literal_first {
            (literal, other)
        } else {
            (other, literal)
        }))
    }

    /// The ways to call the `operator` overloads of `op` on `args`, best first: a plain match,
    /// then `!=` as the negated `==`, then a `#symmetric` overload with the operands swapped.
    fn operator_attempts(
        &mut self,
        scope: ScopeId,
        op: ast::BinOp,
        args: &[CallArg],
    ) -> Result<Vec<OperatorAttempt>> {
        let text = binop_text(op);
        let tys: Vec<TypeId> = args
            .iter()
            .filter_map(|a| a.op.as_ref().map(Operand::ty))
            .collect();
        let mut attempts = Vec::new();
        // `a != b` without a matching `operator !=` is `!(a == b)`.
        let shapes: &[(&str, bool)] = if op == ast::BinOp::Ne {
            &[(text, false), ("==", true)]
        } else {
            &[(text, false)]
        };

        let mut symmetric = Vec::new();

        for &(text, negate) in shapes {
            let found = self.operand_operator_candidates(scope, text, &tys)?;

            if found.is_empty() {
                continue;
            }

            let swappable: Vec<ProcId> = found
                .iter()
                .copied()
                .filter(|&p| self.proc(p).lit.header.flags.symmetric())
                .collect();

            if !swappable.is_empty() {
                symmetric.push((swappable, negate));
            }

            attempts.push(OperatorAttempt {
                procs: found,
                args: args.to_vec(),
                negate,
                swapped: false,
            });
        }

        // Swapped after every written order: `3 != v` is `!(v == 3)` with a `#symmetric` `==`.
        for (procs, negate) in symmetric {
            attempts.push(OperatorAttempt {
                procs,
                args: vec![args[1].clone(), args[0].clone()],
                negate,
                swapped: true,
            });
        }

        Ok(attempts)
    }

    /// The source of `a op b` rewritten as a call of the overload by name, to replace `span`:
    /// the whole expression, or the statement when it is `a op= b`.
    pub(in crate::sema) fn operator_rewrite(
        &self,
        node: Binary<'_>,
        span: Span,
        negate: bool,
        swapped: bool,
    ) -> Rewrite {
        let Binary {
            op,
            a,
            b,
            ..
        } = node;
        let sources = &self.src.sources;
        let (a_text, b_text) = (sources.snippet(a.span), sources.snippet(b.span));
        let between = Span::new(a.span.file, a.span.end as usize, b.span.start as usize);
        let compound = a.span.end <= b.span.start
            && sources.snippet(between).trim() == format!("{}=", binop_text(op));
        let (first, second) = if swapped {
            (b_text, a_text)
        } else {
            (a_text, b_text)
        };
        let prefix = match (compound, negate) {
            (true, _) => format!("{a_text} = "),
            (false, true) => "!".to_string(),
            (false, false) => String::new(),
        };

        Rewrite {
            span,
            prefix,
            args: format!("{first}, {second}"),
        }
    }

    /// Call the `operator` overloads of `op` with checked `args` by the first attempt that
    /// takes them. A failing emission counts as no match.
    fn call_operator(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        node: Binary<'_>,
        args: Vec<CallArg>,
        reports_failure: bool,
        span: Span,
    ) -> Result<Overloaded> {
        let op = node.op;
        let attempts = self.operator_attempts(scope, op, &args)?;
        // Why a candidate's `#modify` turned the operands down, for the error when none fits.
        let mut rejections: Vec<String> = Vec::new();
        // The first overload that took the operands but failed to compile (an error in its
        // body): that error, not "no overload", is the one to report when nothing else fits.
        let mut emit_failure = None;

        for attempt in attempts {
            let (best, errors) = self.rank_candidates(&attempt.procs, &attempt.args, span);

            if best.is_empty() {
                rejections.extend(
                    errors
                        .into_iter()
                        .filter(|e| e.code == Code::ModifyRejectedArguments)
                        .map(|e| e.message),
                );
                continue;
            }

            let (chosen, _) = self.choose_candidate(best, &attempt.args, span, scope)?;
            let proc = chosen.proc;
            let r = match self.emit_call(f, scope, chosen, attempt.args, CallSite::made_up(span)) {
                Ok(r) => r,
                Err(e) => {
                    emit_failure.get_or_insert(e);
                    continue;
                }
            };

            self.ide_note_operator_home(scope, span, proc);
            self.ide_note_operator_use(self.operator_token(node), proc);

            if !attempt.negate {
                return Ok(Overloaded::Called(r));
            }

            let (ty, v) = self.rvalue(f, r, span)?;
            let b = self.truthy(f, ty, v, span)?;
            let one = f.b.iconst(ir::Ty::I8, 1);

            return Ok(Overloaded::Called(Operand::Value {
                ty: TypeId::BOOL,
                val: f.b.bin(ir::BinOp::Xor, ir::Ty::I8, b, one),
            }));
        }

        if reports_failure && let Some(e) = emit_failure {
            return Err(e);
        }

        let tys: Vec<TypeId> = args
            .iter()
            .filter_map(|a| a.op.as_ref().map(Operand::ty))
            .collect();
        let procs = self.operand_operator_candidates(scope, binop_text(op), &tys)?;

        // An operand whose type the editor could not work out (the declaration that gave it one
        // failed, and says why) matches no overload, and that says nothing about the overloads.
        let unknown = tys.iter().any(|&t| self.is_stand_in(t));

        if reports_failure && !procs.is_empty() && !unknown {
            // No overload takes the struct operands: say so without naming a candidate, and
            // list the candidates as notes.
            let names: Vec<String> = args
                .iter()
                .filter_map(|a| a.op.as_ref().map(|o| self.ty.types.name(o.ty())))
                .collect();
            let text = binop_text(op);
            let mut d = Diagnostic::new(
                Code::CallNoOperator,
                span,
                format!(
                    "no `operator {text}` for {}{}",
                    names
                        .iter()
                        .map(|n| format!("`{n}`"))
                        .collect::<Vec<_>>()
                        .join(" and "),
                    super::among(procs.len())
                ),
            );

            for message in rejections {
                d = d.with_note(Span::NONE, message);
            }

            let homes = self.operand_homes(&tys);

            for (header, reason) in self.near_miss_notes(&procs, &args, &[], &homes, span) {
                d = d.with_note(header, reason);
            }

            let rewrite = self.operator_rewrite(node, span, false, false);

            return Err(Box::new(self.with_missing_operator_help(
                scope,
                d,
                text,
                &tys,
                &args,
                &procs,
                Some(rewrite),
            )));
        }

        Ok(Overloaded::Declined(rejections))
    }

    /// Does any of `procs` accept `args`? Nothing is emitted.
    pub(in crate::sema) fn any_accepts(
        &mut self,
        procs: &[ProcId],
        args: &[CallArg],
        span: Span,
    ) -> bool {
        procs
            .iter()
            .any(|&p| self.match_candidate(p, args, span).is_ok())
    }

    /// Call the best of `procs` for `args`, ranked as for an ordinary call.
    pub(in crate::sema) fn try_call(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        procs: &[ProcId],
        args: Vec<CallArg>,
        span: Span,
    ) -> Result<Operand> {
        let (best, _) = self.rank_candidates(procs, &args, span);

        if best.is_empty() {
            return err(Code::CallNoOperator, span, "no operator overload matches");
        }

        let (chosen, _) = self.choose_candidate(best, &args, span, scope)?;

        self.ide_note_operator_home(scope, span, chosen.proc);
        self.emit_call(f, scope, chosen, args, CallSite::made_up(span))
    }

    /// Calls the overload of the unary operator `op` for a struct `operand`. Returns `Ok(None)` when `operand` is not a struct, when `op` is not `-`, `!` or `~`, or when `!` has no overload.
    ///
    /// Without an overload, `-` and `~` on a struct fail with `UnsupportedOperation`.
    pub fn try_unary_operator_overload(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        op: ast::UnOp,
        operand: &Operand,
        (span, operand_span): (Span, Span),
    ) -> Result<Option<Operand>> {
        if !matches!(
            self.ty.types.kind(self.ty.types.repr_struct(operand.ty())),
            TypeKind::Struct(_)
        ) {
            return Ok(None);
        }

        let text = match op {
            ast::UnOp::Neg => "-",
            ast::UnOp::Not => "!",
            ast::UnOp::BitNot => "~",
            _ => return Ok(None),
        };
        let procs = self.operand_operator_candidates(scope, text, &[operand.ty()])?;

        if procs.is_empty() {
            if op == ast::UnOp::Not {
                return Ok(None);
            }

            // Neither `-` nor `~` has a builtin meaning for a struct.
            let what = if op == ast::UnOp::Neg {
                "negate"
            } else {
                "bit-complement"
            };
            let d = Diagnostic::new(
                Code::UnsupportedOperation,
                span,
                format!("cannot {what} {}", self.ty.types.name(operand.ty())),
            );
            let rewrite = Rewrite {
                span,
                prefix: String::new(),
                args: self.src.sources.snippet(operand_span).to_string(),
            };

            return Err(Box::new(self.with_missing_operator_help(
                scope,
                d,
                text,
                &[operand.ty()],
                &[operand_arg(scope, span, operand)],
                &[],
                Some(rewrite),
            )));
        }

        let args = vec![operand_arg(scope, span, operand)];

        let r = self.call_operator_procs(f, scope, &procs, args, span)?;
        let before = Span::new(span.file, span.start as usize, operand_span.start as usize);
        let end = span.start as usize + self.src.sources.snippet(before).trim_end().len();

        self.ide_note_called_operator(f, Span::new(span.file, span.start as usize, end));

        Ok(Some(r))
    }

    /// Calls the `text` operator overload of the struct `base`, or of the struct it points to, with `index`. Returns `Ok(None)` when `base` is not a struct or no overload takes it as its first parameter, so that built-in indexing applies. `written` is the base's type as the code wrote it, before a struct place was taken by address.
    #[expect(
        clippy::too_many_arguments,
        reason = "an operator call's operands and context"
    )]
    pub fn try_index_operator_overload(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        text: &str,
        base: &Operand,
        written: TypeId,
        index: &Operand,
        span: Span,
    ) -> Result<Option<Operand>> {
        let bt = base.ty();
        let target = self.ty.types.pointee(bt).unwrap_or(bt);

        if !matches!(self.ty.types.kind(target), TypeKind::Struct(_)) {
            return Ok(None);
        }

        let procs = self.index_operator_candidates(scope, text, written, target)?;

        if procs.is_empty() {
            return Ok(None);
        }

        let args = vec![
            CallArg {
                name: None,
                spread: false,
                expr: None,
                op: Some(base.clone()),
                span,
                scope,
                written: None,
                own: OwnType::Unknown,
            },
            CallArg {
                name: None,
                spread: false,
                expr: None,
                op: Some(index.clone()),
                span,
                scope,
                written: None,
                own: OwnType::Unknown,
            },
        ];
        let r = self.call_operator_procs(f, scope, &procs, args, span)?;

        // The closing bracket stands for the operator: no other use starts there.
        if span.end > span.start {
            self.ide_note_called_operator(
                f,
                Span::new(span.file, span.end as usize - 1, span.end as usize),
            );
        }

        // `operator []` returning a pointer is an lvalue.
        Ok(Some(match r {
            Operand::Value {
                ty,
                val,
            } if self.ty.types.pointee(ty).is_some_and(|p| p != TypeId::VOID)
                && self.ty.types.pointee(ty) != Some(target) =>
            {
                let _ = val;

                Operand::Value {
                    ty,
                    val,
                }
            }
            other => other,
        }))
    }
}

pub(crate) fn binop_text(op: ast::BinOp) -> &'static str {
    use ast::BinOp::{
        Add, And, BitAnd, BitOr, BitXor, Div, Eq, Ge, Gt, Le, Lt, Mul, Ne, Or, Rem, Rotl, Rotr,
        Shl, Shr, ShrLogical, Sub,
    };

    match op {
        Add => "+",
        Sub => "-",
        Mul => "*",
        Div => "/",
        Rem => "%",
        BitAnd => "&",
        BitOr => "|",
        BitXor => "^",
        Shl => "<<",
        Shr => ">>",
        ShrLogical => ">>,logical",
        Rotl => "<<<",
        Rotr => ">>>",
        Eq => "==",
        Ne => "!=",
        Lt => "<",
        Le => "<=",
        Gt => ">",
        Ge => ">=",
        And => "&&",
        Or => "||",
    }
}

impl TypeState {
    /// Scope a struct (or pointer to one) was declared in, for its
    /// `for_expansion` protocol.
    pub fn struct_home_scope(&self, t: TypeId) -> Option<ScopeId> {
        let t = self.types.pointee(t).unwrap_or(t);
        let s = self.types.as_struct(self.types.repr_struct(t))?;

        self.struct_asts.get(&s).map(|src| src.scope)
    }

    pub(in crate::sema) fn overloadable(&self, ty: TypeId) -> bool {
        matches!(
            self.types.kind(ty),
            TypeKind::Struct(_)
                | TypeKind::Array { .. }
                | TypeKind::Pointer(_)
                | TypeKind::Enum(_)
                | TypeKind::Distinct(_)
        )
    }
}
