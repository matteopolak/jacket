//! Calls: overload resolution, polymorphic inference, argument lowering,
//! builtin procedures, macro expansion and operator overloading.
//!
//! Layout:
//! - `mod.rs`        `check_call`, candidate ranking and matching, argument costs
//! - `infer`         `$T` inference and type-pattern matching
//! - `baking`        baked (`$x`) parameter values and constant packs
//! - `emit`          lowering a resolved call and its arguments
//! - `intrinsics`    `#intrinsic` procedures and atomics
//! - `builtins`      built-in procedures (`size_of`, `type_of`, ...)
//! - `macro_expand`  `#expand` macro calls
//! - `operators`     operator overloading
use super::convert;
use super::expr::takes_context_type;
use super::lower::{FnCtx, MacroFrame, Operand};
use super::procs::{ProcTarget, Signature};
use super::scope::{BuiltinProc, EntityKind, EntityState, Resolved, ScopeKind, UsingEntry};
use super::{
    Arc, Compiler, Diagnostic, ModuleId, PackKey, PreludeType, ProcId, ProcTypeParams, Result,
    ScopeId, Span, Sym, TypeId, Value, asm, ast, err, ir, procs, scope, value,
};
use crate::ast::ExprKind as E;
use crate::diagnostics::Code;
use crate::ide::Recorder;
use crate::ir::Ty;
use crate::macros::raw_enum;
use crate::source::{Applicability, Suggestion};
use crate::target::TargetCpu;
use crate::types::{ArrayKind, TypeKind};

mod as_bases;
pub(in crate::sema) use as_bases::Wanted;
mod baking;
mod builtins;
mod constants;
mod cost;
mod count_hints;
mod emit;
mod infer;
mod intrinsics;
mod lenient;
mod lenient_forms;
mod macro_expand;
mod matching;
mod near_miss;
mod operators;
mod order;
mod overload_sets;
mod poly_hints;
mod precheck;
mod slots;
mod tightest_fit;
mod type_lists;

pub(crate) use macro_expand::Returned;
pub(super) use operators::Overloaded;
pub(crate) use operators::binop_text;

pub(super) use self::infer::own_instance_key;
pub(in crate::sema) use self::near_miss::among;
pub(in crate::sema) use self::overload_sets::{LARGE_OVERLOAD_SET, OverloadSet};
pub(super) use self::slots::header_poly_names;
pub(in crate::sema) use self::slots::poly_names;
use self::slots::{c_vararg_promote, is_poly_var_arg};

/// How a `$$` parameter is treated at one call.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum AutoBake {
    Runtime,
    Baked,
    /// Constant argument with no `Value` (`"str".data`): runtime, but `is_constant` is true.
    ConstRuntime,
}

/// The hidden constant marking parameter `name` as constant in an auto-bake variant.
fn const_marker(name: Sym) -> Sym {
    Sym::intern(&format!("$const:{name}"))
}

/// Where a call is made.
#[derive(Clone, Copy)]
pub struct CallSite {
    /// The call written there (`ast::ExprKind::Call`), under which what it runs is recorded;
    /// `None` for a call checking makes up, such as an operator's.
    pub node: Option<ast::AstId>,
    pub span: Span,
}

impl CallSite {
    /// A call nothing is recorded for.
    pub(in crate::sema) fn made_up(span: Span) -> Self {
        Self {
            node: None,
            span,
        }
    }
}

/// A call argument: either already checked, or deferred until the parameter
/// type is known (`.MEMBER`, `.{...}`, `xx value`...).
#[derive(Clone)]
pub struct CallArg {
    /// The name of a named argument, and where it is written.
    pub name: Option<ast::Ident>,
    pub spread: bool,
    pub expr: Option<ast::Expr>,
    pub op: Option<Operand>,
    pub span: Span,
    pub scope: ScopeId,
    /// Which of the arguments written at the call this is (without the `,,` ones); `None` for one
    /// checking made up.
    pub written: Option<u32>,
    pub own: OwnType,
}

/// What a deferred argument is before a parameter gives it a type. Overloads rank by it.
#[derive(Clone)]
pub enum OwnType {
    /// It has no type of its own (`.{...}`, a lambda), or there is one candidate to take it.
    Unknown,
    /// `xx value`, with what `value` is.
    AutoCast(Operand),
    /// An expression left unchecked because an overload takes it as `Code`, with what it is as a
    /// value.
    Value(Operand),
    /// Such an expression that is not a value where the call is, and why.
    OnlyCode(Box<Diagnostic>),
}

impl CallArg {
    /// Where a conversion of this argument applies: its expression, or just its span when the
    /// argument was checked before the call and carries no expression.
    pub(in crate::sema) fn site(&self) -> convert::Site<'_> {
        match &self.expr {
            Some(e) => e.into(),
            None => convert::Site::opaque(self.span),
        }
    }
}

/// How a parameter receives its value.
#[derive(Clone, Debug)]
pub(crate) enum Slot {
    Arg(usize),
    Variadic(Vec<usize>),
    Spread(usize),
    Default,
}

struct Candidate {
    proc: ProcId,
    slots: Vec<Slot>,
    cost: u32,
    /// How much type structure a polymorphic header pins down (`*$T` beats `$T`).
    specificity: u32,
    /// How many members the literal arguments leave to their defaults: fewer fits better.
    fit: u32,
    /// A spread shares its variadic parameter with other arguments, which the call rejects: any
    /// candidate that takes the arguments otherwise is preferred.
    mixed_spread: bool,
}

pub(in crate::sema) fn is_deferred(expr: &ast::Expr) -> bool {
    takes_context_type(expr)
        || matches!(
            &expr.kind,
            E::Cast {
                ty: None,
                ..
            } | E::Ifx { .. }
                | E::Lambda { .. }
        )
        || inferred_flags(expr)
        || autocast_arithmetic(expr)
        || literal_arithmetic(expr)
}

/// `.{300, -1} * scale`: arithmetic whose left operand is an untyped struct literal builds
/// that literal as the parameter's type, so the operator is looked up on it (`ui_builder`).
fn literal_arithmetic(expr: &ast::Expr) -> bool {
    arithmetic_literal(expr).is_some()
}

/// The untyped struct literal that arithmetic like `.{1, 1, 1} * s * t` builds as its
/// parameter's type, if `expr` is such arithmetic.
pub(super) fn arithmetic_literal(expr: &ast::Expr) -> Option<&ast::Expr> {
    match &expr.kind {
        E::Binary(ast::BinOp::Add | ast::BinOp::Sub | ast::BinOp::Mul | ast::BinOp::Div, a, _) => {
            match a.kind {
                E::StructLit {
                    ty: None, ..
                } => Some(a),
                _ => arithmetic_literal(a),
            }
        }
        _ => None,
    }
}

/// `xx a + 1`: arithmetic on an autocast and literals takes the parameter's type. Bitwise
/// operators take any other operand (`xx a1 | h1` with flag constants passed as a `u64`).
fn autocast_arithmetic(expr: &ast::Expr) -> bool {
    let (a, b) = match &expr.kind {
        E::Binary(ast::BinOp::Add | ast::BinOp::Sub | ast::BinOp::Mul | ast::BinOp::Div, a, b) => {
            (a, b)
        }
        E::Binary(ast::BinOp::BitOr | ast::BinOp::BitAnd | ast::BinOp::BitXor, a, b) => {
            let bare = |e: &ast::Expr| {
                matches!(
                    e.kind,
                    E::Cast {
                        ty: None,
                        ..
                    }
                )
            };

            if bare(a) || bare(b) {
                return true;
            }

            (a, b)
        }
        _ => return false,
    };
    let autocast = |e: &ast::Expr| {
        matches!(
            e.kind,
            E::Cast {
                ty: None,
                ..
            }
        ) || autocast_arithmetic(e)
    };
    let literal = |e: &ast::Expr| matches!(e.kind, E::Int(..) | E::Float(..) | E::Char(_));

    (autocast(a) && (literal(b) || autocast(b))) || (literal(a) && autocast(b))
}

/// `.A | .B`, `.A & ~.B`: enum flag arithmetic built only from inferred members.
fn inferred_flags(expr: &ast::Expr) -> bool {
    match &expr.kind {
        E::InferredMember(_) => true,
        E::Unary(ast::UnOp::BitNot, x) => inferred_flags(x),
        E::Binary(ast::BinOp::BitOr | ast::BinOp::BitAnd | ast::BinOp::BitXor, a, b) => {
            inferred_flags(a) && inferred_flags(b)
        }
        _ => false,
    }
}

raw_enum! {
    /// The `atomic_*_order` intrinsics, whose trailing parameter is a constant memory order.
    enum OrderedAtomic by name {
        Load = "atomic_load_order",
        Store = "atomic_store_order",
        Exchange = "atomic_exchange_order",
        Add = "atomic_fetch_add_order",
        Sub = "atomic_fetch_sub_order",
        And = "atomic_fetch_and_order",
        Or = "atomic_fetch_or_order",
        Xor = "atomic_fetch_xor_order",
        CompareExchange = "atomic_compare_exchange_order",
    }
}

impl Compiler {
    /// In a procedure body, a call may not see one overload while a further one of its name is
    /// declared later in that body: the later one would change what the call above it means.
    /// Procedures that are all declared below the call are an ordinary forward reference, and at
    /// file scope order does not matter.
    fn reject_later_overload(&mut self, f: &FnCtx, procs: &[ProcId], call: Span) -> Result<()> {
        let Some(body) = f.proc.and_then(|id| self.proc(id).lit.body_span()) else {
            return Ok(());
        };
        let is_later = |decl: Span| {
            decl.file == call.file
                && body.file == call.file
                && body.start <= call.start
                && call.start < decl.start
                && decl.end <= body.end
        };

        if procs.len() >= LARGE_OVERLOAD_SET
            && let Some(set) = self.caches.overload_sets.get(procs)
            && !set.declares_between(call.file, call.start, body.end)
        {
            return Ok(());
        }

        let Some(later) = procs.iter().find(|&&p| is_later(self.proc(p).span)) else {
            return Ok(());
        };
        let info = self.proc(*later);
        let (decl, home, name) = (info.span, info.scope, info.name);

        let seen_already = procs.iter().any(|&p| !is_later(self.proc(p).span))
            || match self.scope(home).parent {
                Some(up) => self.lookup(up, name).is_ok_and(|found| !found.is_empty()),
                None => false,
            };

        if !seen_already {
            return Ok(());
        }

        Err(Box::new(
            Diagnostic::new(
                Code::CallBeforeLaterOverload,
                call,
                format!(
                    "`{name}` is called before an overload of it that this body declares later"
                ),
            )
            .with_note(decl, "the later overload")
            .with_help("move the declaration above the call"),
        ))
    }

    /// A call as written, with what it says about inlining.
    pub(in crate::sema) fn check_call_expr(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        call: &ast::Expr,
        expected: Option<TypeId>,
    ) -> Result<Operand> {
        let E::Call {
            callee,
            args,
            hint,
        } = &call.kind
        else {
            unreachable!("only calls are checked as calls");
        };

        f.call_hint = ir::InlineHint::from(*hint);
        let site = CallSite {
            node: Some(call.id),
            span: call.span,
        };

        self.check_call(f, scope, callee, args, site, expected)
    }

    /// How many calls this compile checked, counting a call each time: what resolving overloads
    /// costs, in a measure that tests can compare.
    #[must_use]
    pub fn calls_checked(&self) -> u64 {
        self.pr.calls_checked
    }

    /// [`Self::check_call_afresh`], unless the call is nested in another one, is only typed, and was
    /// typed the same way before (see [`NestedCalls`]).
    pub fn check_call(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        callee: &ast::Expr,
        args: &[ast::Arg],
        site: CallSite,
        expected: Option<TypeId>,
    ) -> Result<Operand> {
        let nested = self.pr.call_depth > 0;
        let key = site
            .node
            .filter(|_| nested && f.type_only)
            .map(|node| (node, scope, expected));

        if let Some(known) = key.and_then(|key| self.pr.nested_calls.get(&key)) {
            let known = known.clone();

            return self.replay_call(f, known?, site.span);
        }

        self.pr.call_depth += 1;
        let result = self.check_call_afresh(f, scope, callee, args, site, expected);

        self.pr.call_depth -= 1;

        if !nested {
            self.pr.nested_calls.clear();
        } else if let Some(key) = key {
            let keeps = matches!(
                result,
                Err(_)
                    | Ok(Operand::Value { .. }
                        | Operand::Place { .. }
                        | Operand::Const { .. }
                        | Operand::Type(_)
                        | Operand::Void)
            );

            if keeps {
                self.pr.nested_calls.insert(key, result.clone());
            }
        }

        result
    }

    /// A kept result as a value of `f`, which is not the procedure that first typed the call.
    fn replay_call(&mut self, f: &mut FnCtx, known: Operand, span: Span) -> Result<Operand> {
        Ok(match known {
            Operand::Value {
                ty, ..
            } => Operand::Value {
                ty,
                val: self.zero_param(f, ty, span)?,
            },
            Operand::Place {
                ty, ..
            } => {
                let size = self.size_of(ty, span)?;
                let align = self.align_of(ty, span)?;

                Operand::Place {
                    ty,
                    addr: f.b.alloca(size.max(1), align),
                }
            }
            other => other,
        })
    }

    /// Checks the call `callee(args)`, emits it into `f` and returns its result. `expected` is the type the context wants, if known.
    ///
    /// A call with `,,` arguments runs with a modified copy of the context. A type as the callee fails with `CallCannotType`, except a polymorphic struct's name, which instantiates it.
    fn check_call_afresh(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        callee: &ast::Expr,
        args: &[ast::Arg],
        site: CallSite,
        expected: Option<TypeId>,
    ) -> Result<Operand> {
        let CallSite {
            node,
            span,
        } = site;
        // Calls in the callee, the arguments and the context overrides are calls of their own.
        let hint = std::mem::take(&mut f.call_hint);

        self.pr.calls_checked += 1;

        if args.iter().any(|a| a.context) {
            // `f(x,, allocator = temp)`: call with a modified copy of the context.
            let (overrides, plain): (Vec<ast::Arg>, Vec<ast::Arg>) =
                args.iter().cloned().partition(|a| a.context);
            let ctx = self.context_with_overrides(f, scope, &overrides, span)?;
            let saved = f.lifetime_current_context();

            f.set_context(Some(ctx));
            f.call_hint = hint;
            let result = self.check_call(f, scope, callee, &plain, site, expected);

            f.set_context(saved);

            return result;
        }

        let callee_op = self.check_expr(f, scope, callee, None)?;

        match callee_op {
            Operand::Builtin(b) => self.check_builtin(f, scope, b, args, expected, span),
            Operand::PolyStruct(ps) => self.instantiate_poly_call(scope, ps, args, span),
            Operand::Procs(procs) => {
                self.reject_later_overload(f, &procs, callee.span)?;

                let interpolated = self.expand_interpolation(&procs, args, span)?;
                let args = interpolated.as_deref().unwrap_or(args);
                let spelled = self.bare_member_args(scope, &procs, args)?;
                let args = spelled.as_deref().unwrap_or(args);
                let set = self.overload_set(&procs);
                let set = set.as_deref();
                let as_code = self.macro_code_args(set, &procs, args);
                let mut discarded = self.discarded_args(set, &procs, args);
                let postponed = self.postponed_args(&procs, args);
                // Typed without being evaluated, like a `#discard` argument.
                let postponed: Vec<usize> = postponed
                    .into_iter()
                    .filter(|&i| !discarded.get(i).copied().unwrap_or(false))
                    .collect();

                for &i in &postponed {
                    discarded.resize(args.len(), false);
                    discarded[i] = true;
                }

                let hints = self.float_param_hints(set, &procs, args);
                let mut call_args =
                    self.precheck_args_deferring(f, scope, args, &as_code, &discarded, &hints)?;

                if procs.len() > 1 {
                    self.find_own_types(&mut call_args);
                }

                let wants_code = self.wants_caller_code(set, &procs);

                f.call_hint = hint;
                f.postponed_args = postponed;

                if !wants_code {
                    f.last_called = None;
                    let result = self.call_procs(f, scope, &procs, call_args, site);

                    self.record_callee_type(f, callee);

                    return result;
                }

                let call = ast::Expr {
                    kind: E::Call {
                        callee: Box::new(callee.clone()),
                        args: args.to_vec().into(),
                        hint: ast::CallHint::None,
                    },
                    span,
                    parens: None,
                    // Only the expression asks for its id back, never what it calls.
                    id: node.unwrap_or_else(ast::AstId::fresh),
                };

                self.pr.calls_in_flight.push((Arc::new(call), scope));
                f.last_called = None;
                let result = self.call_procs(f, scope, &procs, call_args, site);

                self.pr.calls_in_flight.pop();
                self.record_callee_type(f, callee);
                result
            }
            Operand::Type(t) => {
                // A bare `Table` parameter binds the name to the instance it was given, yet
                // `Table(string, s64)` in the body still names the polymorphic struct.
                if let E::Ident(name) = &callee.kind
                    && let Some(ps) = self.poly_struct_of_instance(*name, t)
                {
                    return self.instantiate_poly_call(scope, ps, args, span);
                }

                // `Type(x)` is not Jai; but `T.{}` etc are handled elsewhere.
                let name = self.ty.types.name(t);
                let mut d = Diagnostic::new(
                    Code::CallCannotType,
                    span,
                    format!("cannot call the type `{name}`"),
                );

                // `s32(x)`: a conversion is written `cast(s32) x`.
                if let [arg] = args
                    && arg.name.is_none()
                    && arg.target.is_none()
                    && !arg.spread
                    && !arg.context
                    && (self.ty.types.is_integer(t) || self.ty.types.is_float(t))
                    && let Some(text) = convert::wrapped_text(
                        &self.src.sources,
                        (&arg.value).into(),
                        &convert::Wrap::cast(name.clone()),
                    )
                {
                    d = d.with_suggestion(
                        Suggestion::replace(
                            format!("to convert a value to `{name}`, write `{text}`"),
                            span,
                            text,
                            Applicability::MaybeIncorrect,
                        )
                        .with_action(format!("Convert with `cast({name})`")),
                    );
                }

                Err(Box::new(d))
            }
            other => {
                let parameters = self.callable_operand_parameters(&other)?;
                let (ty, v) = self.rvalue(f, other, span)?;
                let call_args =
                    self.indirect_args(f, scope, ty, parameters.as_deref(), args, span)?;

                self.call_indirect(f, ty, v, parameters, call_args, span)
            }
        }
    }

    /// `Name(arguments)` for the polymorphic struct `ps`: the instance type.
    fn instantiate_poly_call(
        &mut self,
        scope: ScopeId,
        ps: value::PolyStructId,
        args: &[ast::Arg],
        span: Span,
    ) -> Result<Operand> {
        let mut values = Vec::new();

        for (i, a) in args.iter().enumerate() {
            let expected = match &a.value.kind {
                E::InferredMember(_) => self.poly_struct_param_type(ps, i, a.name.map(|n| n.name)),
                E::ArrayLit {
                    ty: None,
                    elems,
                } if self.poly_struct_param_is_code_array(ps, i, a.name.map(|n| n.name)) => {
                    Some(self.ty.types.array(
                        TypeId::CODE,
                        crate::types::ArrayKind::Fixed(elems.len() as u64),
                    ))
                }
                _ => None,
            };

            values.push((
                a.name.map(|n| n.name),
                self.eval_const_or_run(scope, &a.value, expected)?,
            ));
        }

        let ty = self.instantiate_struct(ps, values, span)?;

        self.ide_note_struct_arguments(ty, args);
        Ok(Operand::Type(ty))
    }

    /// The polymorphic struct called `name` that `ty` is an instance of.
    fn poly_struct_of_instance(&self, name: Sym, ty: TypeId) -> Option<value::PolyStructId> {
        self.ty
            .poly_structs
            .iter()
            .position(|poly| {
                poly.name == name
                    && poly.origin.is_none()
                    && poly.instances.values().any(|&t| t == ty)
            })
            .map(|i| value::PolyStructId(i as u32))
    }

    /// What still separates equally cheap candidates: a fixed-arity header beats a variadic
    /// header even when its pack is empty (so a `$text` overload can specialise the no-argument
    /// call), a non-polymorphic one beats a polymorphic one, a more specific header beats a
    /// looser one, one that fills fewer parameters from their defaults beats one that fills more
    /// (`f(a, b)` over `f(a, b, c := 0)` for the call `f(1, 2)`), and one that does not hand an
    /// argument to a constant parameter with a default (`$flag := true`) beats one that does.
    fn candidate_rank(&self, c: &Candidate) -> (bool, bool, std::cmp::Reverse<u32>, usize, u32) {
        let params = &self.proc(c.proc).lit.header.params;
        let constants_given = c
            .slots
            .iter()
            .zip(params)
            .filter(|(slot, p)| p.baked && p.default.is_some() && !matches!(slot, Slot::Default))
            .count();
        let variadic = params.iter().any(|param| param.variadic);
        let defaulted = c
            .slots
            .iter()
            .filter(|s| matches!(s, Slot::Default))
            .count();

        (
            variadic,
            self.proc(c.proc).bindings.is_some(),
            std::cmp::Reverse(c.specificity),
            defaulted,
            u32::try_from(constants_given).unwrap_or(u32::MAX),
        )
    }

    /// Sort equally cheap candidates so the preferred one is first, and say whether the first
    /// two are still equally good. Only the candidates tied with the first stay in `best`'s
    /// leading run.
    fn order_candidates(&self, best: &mut [Candidate]) -> bool {
        if best.len() > 1 {
            best.sort_by_key(|c| self.candidate_rank(c));
        }

        best.len() > 1 && self.candidate_rank(&best[0]) == self.candidate_rank(&best[1])
    }

    /// Two or more candidates that take the arguments equally well, and none better: the call
    /// does not say which one it means.
    fn ambiguous_overloads(&self, best: &[Candidate], args: &[CallArg], span: Span) -> Diagnostic {
        let name = self.proc(best[0].proc).name.to_string();
        let mut d = Diagnostic::new(
            Code::CallProcedureMatchesPossible,
            span,
            format!(
                "Procedure call matches {} possible overloads: `{name}` is ambiguous for these arguments.",
                best.len()
            ),
        );

        for c in best {
            d = d.with_note(self.proc(c.proc).span, "this overload matches");
        }

        match self.literal_spellings(best, args) {
            Some(spellings) => d.with_help(format!(
                "write the literal's type to choose one: {spellings}"
            )),
            None => match self
                .qualify_help(best, &name)
                .or_else(|| self.cast_help(best, args))
            {
                Some(help) => d.with_help(help),
                None => d.with_help(
                    "make one overload more specific than the others, or rename one of them",
                ),
            },
        }
    }

    /// When the tied candidates come from two imported modules, neither of which the program can
    /// edit, the way out is to name one import and call through it.
    fn qualify_help(&self, best: &[Candidate], name: &str) -> Option<String> {
        let mut modules = Vec::new();

        for c in best {
            let module = self.scope(self.proc(c.proc).scope).module;

            if Some(module) == self.ns.main_module {
                return None;
            }

            if !modules.contains(&module) {
                modules.push(module);
            }
        }

        let [first, .., last] = modules[..] else {
            return None;
        };
        let first = &self.ns.modules[first.0 as usize].name;
        let last = &self.ns.modules[last.0 as usize].name;
        let alias = last.rsplit('/').next()?;

        Some(format!(
            "`{name}` is declared by both `{first}` and `{last}`: import one under a name, as in `{alias} :: #import \"{last}\";`, and call `{alias}.{name}`"
        ))
    }

    /// For the first argument that the candidates take as different scalar types, how to cast it
    /// to each: `` `cast(s32) 10` or `cast(u32) 10` ``.
    fn cast_help(&self, best: &[Candidate], args: &[CallArg]) -> Option<String> {
        args.iter().enumerate().find_map(|(index, arg)| {
            let value = match (&arg.op, &arg.own, arg.expr.as_ref()?) {
                (Some(_), _, value) => value,
                (
                    None,
                    OwnType::AutoCast(_),
                    ast::Expr {
                        kind:
                            E::Cast {
                                value, ..
                            },
                        ..
                    },
                ) => value,
                _ => return None,
            };
            let mut types = Vec::new();

            for c in best {
                let param = c
                    .slots
                    .iter()
                    .position(|slot| matches!(slot, Slot::Arg(i) if *i == index))?;
                let ty = self.proc(c.proc).sig.as_ref()?.params.get(param)?.ty;

                if !matches!(
                    self.ty.types.kind(ty),
                    TypeKind::Int { .. }
                        | TypeKind::Float { .. }
                        | TypeKind::Enum(_)
                        | TypeKind::Distinct(_)
                        | TypeKind::Pointer(_)
                ) {
                    return None;
                }

                if !types.contains(&ty) {
                    types.push(ty);
                }
            }

            if types.len() < 2 {
                return None;
            }

            let written = self.src.sources.snippet(value.span);
            let plain = written
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | '-' | '"' | '\'' | '#'));
            let value = if plain {
                written.to_owned()
            } else {
                format!("({written})")
            };
            let spellings: Vec<_> = types
                .iter()
                .map(|&ty| format!("`cast({}) {value}`", self.ty.types.name(ty)))
                .collect();

            Some(format!(
                "cast the argument to choose one: {}",
                spellings.join(" or ")
            ))
        })
    }

    /// For the first literal that names no type and that the candidates take as different
    /// types, how to write it as each: `` `([] u8).{...}` or `string.{...}` ``. Writing the
    /// type leaves only the candidates that take it.
    fn literal_spellings(&self, best: &[Candidate], args: &[CallArg]) -> Option<String> {
        args.iter().enumerate().find_map(|(index, arg)| {
            let expr = arg.expr.as_ref().filter(|e| takes_context_type(e))?;
            let mut spellings = Vec::new();

            for c in best {
                let param = c
                    .slots
                    .iter()
                    .position(|slot| matches!(slot, Slot::Arg(i) if *i == index))?;
                let ty = self.proc(c.proc).sig.as_ref()?.params.get(param)?.ty;
                let spelling = match &expr.kind {
                    E::StructLit {
                        ..
                    } => format!("{}.{{...}}", self.type_prefix(ty)),
                    E::ArrayLit {
                        ..
                    } => {
                        let TypeKind::Array {
                            elem, ..
                        } = *self.ty.types.kind(ty)
                        else {
                            return None;
                        };

                        format!("{}.[...]", self.type_prefix(elem))
                    }
                    E::InferredMember(member) => {
                        format!("{}.{}", self.type_prefix(ty), member.name)
                    }
                    _ => return None,
                };
                let spelling = format!("`{spelling}`");

                if !spellings.contains(&spelling) {
                    spellings.push(spelling);
                }
            }

            (spellings.len() > 1).then(|| spellings.join(" or "))
        })
    }

    /// `ty` as written before the `.` of a literal: in parentheses unless it is a plain name.
    fn type_prefix(&self, ty: TypeId) -> String {
        let name = self.ty.types.name(ty);
        let plain = name
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '.');

        if plain {
            name
        } else {
            format!("({name})")
        }
    }

    /// Is `proc` brought into the call's scope by a `using` of a module in a body (a procedure,
    /// block or the like) rather than by what a file or the module imports? That `using` is
    /// nearer than anything the module declares, so it is not outranked by the module's own.
    /// A body's `#import` is not a `using`: it ranks with the file's imports.
    fn brought_by_nearer_using(&self, scope: ScopeId, proc: ProcId) -> bool {
        let provider = self.scope(self.proc(proc).scope).module;
        let mut current = Some(scope);

        while let Some(sid) = current {
            let s = self.scope(sid);

            if matches!(
                s.kind,
                ScopeKind::Module | ScopeKind::File | ScopeKind::Root
            ) {
                return false;
            }

            if s.usings
                .iter()
                .any(|u| matches!(u, UsingEntry::Module(m, _) if *m == provider))
            {
                return true;
            }

            current = s.parent;
        }

        false
    }

    /// Whether module `outer` re-exports `inner`: an exported `using M :: #import "M"` of its
    /// own, or of a module it re-exports. `seen` ends a re-export cycle.
    fn module_reexports(&self, outer: ModuleId, inner: ModuleId, seen: &mut Vec<ModuleId>) -> bool {
        if seen.contains(&outer) {
            return false;
        }

        seen.push(outer);
        let module = &self.ns.modules[outer.0 as usize];
        let scope = self.scope(module.scope);

        for &index in &module.exported_using_imports {
            let Some(used) = scope
                .imports
                .get(index)
                .and_then(|entry| self.imported_module(entry))
            else {
                continue;
            };

            if used == inner || self.module_reexports(used, inner, seen) {
                return true;
            }
        }

        false
    }

    /// Whether the procedures `a` and `b` take the same parameter types (none generic), so a
    /// call that fits one fits the other.
    fn same_parameter_types(&self, a: ProcId, b: ProcId) -> bool {
        let (a, b) = (self.proc(a), self.proc(b));

        if a.is_poly || b.is_poly {
            return false;
        }

        let (Some(a), Some(b)) = (&a.sig, &b.sig) else {
            return false;
        };

        a.params.len() == b.params.len()
            && a.params
                .iter()
                .zip(&b.params)
                .all(|(x, y)| x.ty == y.ty && x.variadic == y.variadic)
    }

    /// Drops the candidates that a module's own declaration replaces: a procedure with the same
    /// parameter types as one the module re-exports hides the re-exported one from importers
    /// (a module that redeclares a foreign function beside `using #import "Windows"`).
    fn drop_replaced_reexports(&self, best: &mut Vec<Candidate>) {
        let module_of = |c: &Candidate| self.scope(self.proc(c.proc).scope).module;
        let replaced: Vec<bool> = best
            .iter()
            .map(|c| {
                best.iter().any(|d| {
                    module_of(d) != module_of(c)
                        && self.same_parameter_types(c.proc, d.proc)
                        && self.module_reexports(module_of(d), module_of(c), &mut Vec::new())
                })
            })
            .collect();

        // Modules that re-export each other replace nothing.
        if replaced.iter().all(|&gone| gone) {
            return;
        }

        let mut index = 0;

        best.retain(|_| {
            index += 1;
            !replaced[index - 1]
        });
    }

    /// Is `proc` declared after `#scope_file`? Such a procedure is an entity of its file's scope
    /// alone, which only that file sees.
    fn is_file_private(&self, proc: ProcId) -> bool {
        let info = self.proc(proc);
        // An instance of a polymorphic procedure stands for the declaration it was made from.
        let proc = info.generic.unwrap_or(proc);
        let s = self.scope(info.scope);

        matches!(s.kind, ScopeKind::File)
            && self.scope_names(info.scope, info.name).is_some_and(|ids| {
                ids.iter().any(|&id| {
                    let e = self.entity(id);

                    e.file_private
                        && match &e.state {
                            EntityState::Done(
                                Resolved::Proc(p)
                                | Resolved::Const {
                                    value: Value::Proc(p),
                                    ..
                                },
                            ) => *p == proc,
                            EntityState::Done(Resolved::ProcSet(ps)) => ps.contains(&proc),
                            _ => false,
                        }
                })
            })
    }

    /// The scope a declaration written in `scope` shares with others: the module's own for a
    /// file's exported or module-wide declaration, `scope` for a `#scope_file` one or anything
    /// inside a body.
    fn shared_scope(&self, proc: ProcId) -> ScopeId {
        let scope = self.proc(proc).scope;
        let s = self.scope(scope);

        if matches!(s.kind, ScopeKind::File) && !self.is_file_private(proc) {
            self.ns.modules[s.module.0 as usize].scope
        } else {
            scope
        }
    }

    /// The best of the ranked candidates, and whether another is as good (the editor keeps the
    /// whole overload set then). An untyped integer goes to the tightest fit. Equally good
    /// candidates declared together as different procedures are an error: declaration order
    /// settles nothing. One in an inner scope is nearer, as an inner declaration is to a name of
    /// an outer one, and two candidates of one declaration are not rivals. A procedure the calling
    /// module declares itself is preferred to one it imports, unless a `using` in a body nearer to
    /// the call (`scope`) brings the import in.
    fn choose_candidate(
        &mut self,
        mut best: Vec<Candidate>,
        args: &[CallArg],
        span: Span,
        scope: ScopeId,
    ) -> Result<(Candidate, bool)> {
        let mut ambiguous = self.order_candidates(&mut best);

        if ambiguous {
            let before = best.len();

            self.drop_replaced_reexports(&mut best);
            ambiguous = before == best.len() || self.order_candidates(&mut best);
        }

        if ambiguous {
            self.drop_looser_fits(&mut best, args, scope, span)?;
            ambiguous = self.order_candidates(&mut best);
        }

        // An argument whose type is not known (its declaration failed, and says why) fits every
        // candidate alike, so it cannot say which one the call means.
        let unknown_argument = args
            .iter()
            .any(|a| a.op.as_ref().is_some_and(|op| self.is_stand_in(op.ty())));

        if ambiguous && unknown_argument {
            return Ok((best.swap_remove(0), true));
        }

        if ambiguous {
            let rank = self.candidate_rank(&best[0]);
            let caller = self.scope(scope).module;
            let own = |c: &Candidate| self.scope(self.proc(c.proc).scope).module == caller;
            let tied_run = best
                .iter()
                .take_while(|c| self.candidate_rank(c) == rank)
                .count();
            let own_count = best[..tied_run].iter().filter(|c| own(c)).count();
            let nearer = best[..tied_run]
                .iter()
                .any(|c| !own(c) && self.brought_by_nearer_using(scope, c.proc));

            if own_count > 0 && own_count < tied_run && !nearer {
                best[..tied_run].sort_by_key(|c| !own(c));
                return Ok((best.swap_remove(0), true));
            }

            // The same call matching one declaration in each of two modules: which module is
            // meant does not depend on the order the imports are written in.
            let rivals_abroad = best[..tied_run].iter().any(|a| {
                best[..tied_run].iter().any(|b| {
                    self.proc(a.proc).span != self.proc(b.proc).span
                        && self.scope(self.proc(a.proc).scope).module
                            != self.scope(self.proc(b.proc).scope).module
                })
            });

            if rivals_abroad && !nearer {
                return Err(Box::new(self.ambiguous_overloads(
                    &best[..tied_run],
                    args,
                    span,
                )));
            }

            // A `#scope_file` procedure of the calling file is nearer than one the module shares,
            // as a file's names are looked up before the module's.
            let file = self.file_scope_of(scope);
            let private =
                |c: &Candidate| self.proc(c.proc).scope == file && self.is_file_private(c.proc);
            let private_count = best[..tied_run].iter().filter(|c| private(c)).count();

            if private_count > 0 && private_count < tied_run {
                best[..tied_run].sort_by_key(|c| !private(c));
                return Ok((best.swap_remove(0), true));
            }

            // The files of a module declare into one scope: candidates of two of them are
            // declared together.
            let home = self.shared_scope(best[0].proc);
            let tied = best
                .iter()
                .take_while(|c| self.candidate_rank(c) == rank && self.shared_scope(c.proc) == home)
                .count();
            let declared = self.proc(best[0].proc).span;
            let rivals = best[..tied]
                .iter()
                .any(|c| self.proc(c.proc).span != declared);

            if rivals {
                return Err(Box::new(self.ambiguous_overloads(
                    &best[..tied],
                    args,
                    span,
                )));
            }
        }

        Ok((best.swap_remove(0), ambiguous))
    }

    /// Contextual types for an unfinished argument. The hole contributes no value or shape;
    /// other arguments still infer type variables and reject incompatible candidates.
    pub(crate) fn inferred_argument_types(
        &mut self,
        procs: &[ProcId],
        args: &[CallArg],
        argument: usize,
        span: Span,
    ) -> Vec<TypeId> {
        let mut args = args.to_vec();

        args[argument].op = None;
        args[argument].expr = None;
        self.probing_types(|this| {
            let (mut best, _) = this.rank_candidates(procs, &args, span);

            this.order_candidates(&mut best);
            let Some(first) = best.first() else {
                return Vec::new();
            };
            let rank = this.candidate_rank(first);
            let mut types = Vec::new();

            for candidate in &best {
                if this.candidate_rank(candidate) != rank {
                    break;
                }

                if let Ok(Some(ty)) = this.argument_param_type(candidate, argument, span)
                    && !types.contains(&ty)
                {
                    types.push(ty);
                }
            }

            types
        })
    }

    /// Runs `probe` as a contextual type probe: it may inspect signatures and check
    /// expressions but never executes compile-time code, and what it could not decide is not
    /// an error of the program, so the editor keeps none of the errors it recorded.
    pub(crate) fn probing_types<T>(&mut self, probe: impl FnOnce(&mut Self) -> T) -> T {
        let previous = std::mem::replace(&mut self.ed.type_probe, true);
        let recorded = self.ed.error_mark();
        let result = probe(self);

        self.ed.forget_errors(recorded);
        self.ed.type_probe = previous;
        result
    }

    /// A callee naming procedures has the type of the one its call chose.
    fn record_callee_type(&mut self, f: &mut FnCtx, callee: &ast::Expr) {
        if let Some(p) = f.last_called.take()
            && !self.proc(p).is_poly
            && let Ok(ty) = self.proc_type(p, callee.span)
        {
            self.note_type(f, callee.id, ty);
        }
    }

    /// Resolve and emit a call to one of `procs`.
    pub fn call_procs(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        procs: &[ProcId],
        args: Vec<CallArg>,
        site: CallSite,
    ) -> Result<Operand> {
        self.call_procs_as(f, scope, procs, args, site, false)
    }

    /// [`Self::call_procs`] for operator syntax: the call that `a + b`, `-a`, `a[i]` or
    /// `a += b` stands for, whose chosen overload is noted for the lints when only the
    /// operand's type reaches it.
    pub(in crate::sema) fn call_operator_procs(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        procs: &[ProcId],
        args: Vec<CallArg>,
        span: Span,
    ) -> Result<Operand> {
        self.call_procs_as(f, scope, procs, args, CallSite::made_up(span), true)
    }

    fn call_procs_as(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        procs: &[ProcId],
        mut args: Vec<CallArg>,
        site: CallSite,
        operator: bool,
    ) -> Result<Operand> {
        let span = site.span;
        let postponed = std::mem::take(&mut f.postponed_args);

        // A multi-value call result passes its first value.
        if args.len() == 1
            && let Some(Operand::Multi(values)) = &args[0].op
        {
            let a = args[0].clone();

            args = vec![CallArg {
                name: a.name,
                spread: false,
                expr: None,
                op: Some(values[0].clone()),
                span: a.span,
                scope: a.scope,
                written: a.written,
                own: OwnType::Unknown,
            }];
        }

        // An argument naming a procedure whose signature is wrong is that error, not a mismatch
        // with each candidate.
        for arg in &args {
            if let Some(Operand::Procs(named)) = &arg.op
                && let [only] = named[..]
                && !self.proc(only).is_poly
            {
                self.proc_type(only, arg.span)?;
            }
        }

        let (mut best, mut errors) = self.rank_candidates(procs, &args, span);

        // A candidate's own declaration is wrong, whichever overload the call picks.
        if let Some(i) = errors
            .iter()
            .position(|e| e.code == Code::ModifyWithoutPolymorphs)
        {
            return Err(Box::new(errors.swap_remove(i)));
        }

        // Two positional arguments that match no overload may match a `#symmetric` one with
        // the arguments exchanged.
        if best.is_empty() && args.len() == 2 && args.iter().all(|a| a.name.is_none() && !a.spread)
        {
            let symmetric: Vec<ProcId> = procs
                .iter()
                .copied()
                .filter(|&p| self.proc(p).lit.header.flags.symmetric())
                .collect();

            if !symmetric.is_empty() {
                let swapped = vec![args[1].clone(), args[0].clone()];
                let (b, e) = self.rank_candidates(&symmetric, &swapped, span);

                if !b.is_empty() {
                    (best, errors, args) = (b, e, swapped);
                }
            }
        }

        if best.is_empty() {
            if self.ed.is_live() {
                self.ide_note_unmatched_inferred(procs, &args, span);
            }

            let name = procs
                .first()
                .map_or_default(|&p| self.proc(p).name.to_string());

            let only = match procs {
                [_] => Some(0),
                // No candidate has a use for the name, so it is the problem, not the overloads.
                _ if errors.iter().all(|e| e.code == Code::UnknownIdentifier) => Some(0),
                _ => self.only_candidate_to_report(procs, &args, span),
            };

            if let Some(only) = only {
                let error = errors.into_iter().nth(only);

                return Err(Box::new(self.call_mismatch(
                    procs[only],
                    &name,
                    error,
                    span,
                )));
            }

            let mut d = Diagnostic::new(
                Code::CallNoOverloadMatchesArguments,
                span,
                format!(
                    "no overload of `{name}` matches these arguments{}",
                    near_miss::among(procs.len())
                ),
            );

            let mut notes = self.near_miss_notes(procs, &args, &errors, &[], span);

            if notes.is_empty() {
                notes = self.candidate_notes(procs);
            }

            for (at, note) in notes {
                d = d.with_note(at, note);
            }

            return Err(Box::new(d));
        }

        let (chosen, ambiguous) = self.choose_candidate(best, &args, span, scope)?;

        self.check_format_call(span, chosen.proc, &chosen.slots, &args)?;

        let header = self.proc(chosen.proc).lit.header.clone();

        self.warn_deprecated_params(&header, &chosen.slots, &args);
        self.warn_deprecated_overload(procs, chosen.proc, span);

        if operator {
            self.ide_note_operator_home(scope, span, chosen.proc);
        }

        if self.ed.is_live() {
            self.ide_note_call(span, procs, chosen.proc, &chosen.slots, &args, ambiguous);

            if f.pending_for_body
                .as_ref()
                .is_some_and(|body| body.call_span == span)
            {
                self.ide_note_for_keyword(span, chosen.proc, ambiguous);
            }
        }

        let called = chosen.proc;

        if !postponed.is_empty() {
            let types = self.argument_types(&chosen, args.len(), span)?;

            self.evaluate_in_order(f, &mut args, &postponed, &types)?;
        }

        let result = self.emit_call(f, scope, chosen, args, site);

        f.last_called = Some(called);
        result
    }
}
