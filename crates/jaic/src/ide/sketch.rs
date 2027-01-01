//! Editor facts for polymorphic procedures nothing calls. Such a procedure is never
//! instantiated, so its body is never checked and has no hover or go to definition. For an
//! editor, each one is checked once more as a sketch: an instance whose `$T`s are stand-in
//! types named after them (an empty struct `T`), whose `$N` array sizes are 1 and whose other
//! baked parameters take their default or a zero. Anything may be done with a stand-in: a
//! member `x.name` of a `T` is a stand-in `T.name`, a comparison is a `bool`, it converts to
//! and from every type and iterates like an array. A statement that fails anyway is skipped.
//! The sketch is then forgotten: its errors are dropped and nothing can call it.
mod reads;
use std::sync::Arc;

pub(crate) use reads::Sketched;

use crate::ast;
use crate::fxhash::HashMap;
use crate::ide::removals::Mark;
use crate::ide::{Owner, Recorder};
use crate::intern::Sym;
use crate::sema::lower::{FnCtx, Operand, Origin};
use crate::sema::procs::{self, BodyState, ProcTarget};
use crate::sema::scope;
use crate::sema::value::PolyStructId;
use crate::sema::{Compiler, ProcId, ScopeId, Value};
use crate::source::Span;
use crate::types::{LayoutState, TypeId, TypeKind};

/// The most facts one sketch may add.
const MAX_SKETCH_REFS: usize = 20_000;

impl Compiler {
    /// Check a sketch of every polymorphic procedure of the recorded files that has no
    /// instance. Call after `ide_check_all`, only for an editor: the facts name stand-in types,
    /// which a linter should not see.
    pub fn ide_sketch_polymorphs(&mut self) {
        self.ide_sketch_polymorphs_from(0);
    }

    /// `ide_sketch_polymorphs` for the procedures from `first` on: what an edit declared, in a
    /// compile that was sketched already.
    pub(crate) fn ide_sketch_polymorphs_from(&mut self, first: usize) {
        self.ide_sketch_among(&|_, id| id.0 as usize >= first, first == 0);
    }

    /// `ide_sketch_polymorphs` for `origins`: polymorphic procedures that lost their last
    /// instance when an edit took its last use away.
    pub(crate) fn ide_sketch_origins(&mut self, origins: &[ProcId]) {
        self.ide_sketch_among(&|_, id| origins.contains(&id), false);
    }

    /// Sketches the procedures `chosen` picks that nothing instantiates, as one run of sketches
    /// (`structs`: the generic structs too).
    fn ide_sketch_among(&mut self, chosen: &dyn Fn(&Self, ProcId) -> bool, structs: bool) {
        let (entities, procs) = (self.ns.entities.len(), self.pr.procs.len());
        let Some(ide) = self.ed.facts_mut() else {
            return;
        };

        ide.sketch_runs.push(crate::ide::SketchRun {
            from: crate::ide::SketchMark {
                refs: ide.refs.len(),
                entities,
                procs,
            },
            to: None,
        });
        // Nor do the lint-only facts (expression types, casts, uses) get the stand-ins.
        let lint = std::mem::replace(&mut ide.lint, false);

        ide.sketching = true;
        let mut i = 0;
        let count = self.pr.procs.len();

        // No build runs what nothing expands or instantiates, so it has no effect outside.
        self.ct.interp.host.confine(true);

        while let Some(id) = self
            .pr
            .next_from(&mut i)
            .filter(|id| (id.0 as usize) < count)
        {
            let p = self.proc(id);
            let (file, scope) = (p.span.file, p.scope);

            if !chosen(self, id)
                || !(p.is_poly || p.is_macro)
                || p.bindings.is_some()
                || self.ide_instantiated(id)
                || !p.lit.has_body()
                || self.inside_instance(scope)
                || !self.ide_wants_pub(file)
            {
                continue;
            }

            let frame = self.ide_enter(Owner::Sketch(id));
            let ok = self.ide_sketch(id);

            self.ide_leave(frame);

            if !ok {
                break;
            }
        }

        if structs {
            self.ide_sketch_structs();
        }

        self.ct.interp.host.confine(false);

        let (entities, procs) = (self.ns.entities.len(), self.pr.procs.len());

        if let Some(ide) = self.ed.facts_mut() {
            if let Some(run) = ide.sketch_runs.last_mut() {
                run.to = Some(crate::ide::SketchMark {
                    refs: ide.refs.len(),
                    entities,
                    procs,
                });
            }

            ide.lint = lint;
            ide.sketching = false;
            ide.sketch_types.clear();
            ide.sketch_tried.clear();
        }
    }

    /// Whether something instantiated the polymorphic procedure or macro `id` for real, which a
    /// fresh check does not sketch: an instance whose body was checked, or a macro that was
    /// expanded. Overload resolution also makes instances that nothing goes on to use.
    pub(super) fn ide_instantiated(&self, id: ProcId) -> bool {
        let p = self.proc(id);
        let expanded = |i: &ProcId| {
            self.ed
                .facts()
                .is_some_and(|ide| ide.expanded_macros.contains(i))
        };

        p.instances.values().any(|&i| self.ide_body_checked(i))
            || (p.is_macro && (expanded(&id) || p.instances.values().any(expanded)))
    }

    /// The body of instance `id` was checked to its end. Overload resolution makes instances
    /// whose bodies are never needed, and a body may have failed.
    fn ide_body_checked(&self, id: ProcId) -> bool {
        self.proc(id).body_state == BodyState::Done && !self.pr.lenient_failures.contains_key(&id)
    }

    /// Check a sketch of `id`; false when checking it panicked, which may have left the
    /// checker's state half-way.
    fn ide_sketch(&mut self, id: ProcId) -> bool {
        let errors = self.ed.error_mark();
        let (warnings, deferred) = (self.diag.warnings.len(), self.diag.deferred_errors.len());
        let first_new = self.pr.procs.len();
        let asserts = self.ct.asserts.len();
        let refs = self.ide_ref_mark();

        self.ct.sketched = self.ide_sketched(id);
        // A sketch is ordinary checking, but with types nothing was written for: should it
        // trip an assumption, lose the sketch, not the editor's other facts.
        let checked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let Some(bindings) = self.ide_sketch_bindings(id) else {
                return;
            };
            let span = self.proc(id).span;

            if let Some(ide) = self.ed.facts_mut() {
                ide.sketch_root = true;
            }

            let inst = self.instantiate(id, bindings, span);

            if let Some(ide) = self.ed.facts_mut() {
                ide.sketch_root = false;
            }

            if let Ok(inst) = inst {
                self.pr.procs[id.0 as usize]
                    .instances
                    .retain(|_, &mut i| i != inst);
                // A macro is sketched as a procedure: what it reaches in its caller (`x`) is
                // missing, and those statements are skipped.
                self.pr.procs[inst.0 as usize].is_macro = false;

                if let Ok(ProcTarget::Func(root)) = self.proc_func(inst, span) {
                    // A sketch owns only its reachable work. Draining the global queue
                    // retries independent failed bodies after source/compile-time progress,
                    // applying stand-in recovery to real code and repeating its generators.
                    let _ = self.lower_reachable_from(root);
                }
            }
        }));

        self.ct.sketched = None;
        // Forget the sketch: what it queued, its errors, and the bodies that failed.
        let sketch = |p: &ProcId| (p.0 as usize) >= first_new;

        self.pr.body_queue.retain(|p| !sketch(p));
        self.pr.parked_bodies.retain(|p| !sketch(p));
        self.pr.lenient_failures.retain(|p, _| !sketch(p));

        for p in &mut self.pr.procs[first_new..] {
            if p.body_state == BodyState::Queued {
                p.body_state = BodyState::NotNeeded;
            }
        }

        self.ed.forget_errors(errors);
        self.ide_drop_runaway(refs);

        let made = first_new..self.pr.procs.len();

        if let Some(ide) = self.ed.facts_mut() {
            ide.sketched.insert(id, made);
        }

        self.diag.warnings.truncate(warnings);
        self.diag.deferred_errors.truncate(deferred);
        self.ct.asserts.truncate(asserts);
        self.ct.asserts_done = self.ct.asserts_done.min(asserts);
        checked.is_ok()
    }

    /// Where the references recorded from now on begin, for `ide_drop_runaway` and
    /// `ide_index_follow`.
    pub(crate) fn ide_ref_mark(&self) -> Mark {
        self.ed
            .facts()
            .map_or_else(Mark::default, |ide| ide.ref_removals.mark(ide.refs.len()))
    }

    /// Drops what a sketch recorded since `mark` when it ran away (compile-time code generating
    /// without end).
    fn ide_drop_runaway(&mut self, mark: Mark) {
        let Some(ide) = self.ed.facts_mut() else {
            return;
        };
        let first = ide.ref_removals.position(mark);

        if ide.refs.len() - first > MAX_SKETCH_REFS {
            ide.refs.truncate(first);
        }
    }

    /// Bindings for a sketch of `id`, or `None` when a baked parameter has no value to stand in
    /// for it (a `Code`, a struct that is not a stand-in, a variadic pack).
    fn ide_sketch_bindings(&mut self, id: ProcId) -> Option<Vec<(Sym, Value, TypeId)>> {
        let header = self.proc(id).lit.header.clone();
        let scope = self.proc(id).scope;
        let mut sizes: Vec<Sym> = Vec::new();

        crate::ide::for_header_types(&header, &mut |e| {
            if let ast::ExprKind::ArrayType {
                size: ast::ArraySize::Fixed(n),
                ..
            } = &e.kind
                && let ast::ExprKind::PolyVar {
                    name, ..
                } = &n.kind
            {
                sizes.push(*name);
            }
        });
        // `Matrix($T, $M, $N)`: each binds a parameter of the struct, of its type.
        let mut struct_args: Vec<ast::Expr> = Vec::new();

        crate::ide::for_header_types(&header, &mut |e| {
            if let ast::ExprKind::Call {
                args, ..
            } = &e.kind
                && args
                    .iter()
                    .any(|a| matches!(a.value.kind, ast::ExprKind::PolyVar { .. }))
            {
                struct_args.push(e.clone());
            }
        });
        // `$M/Matrix`: an instance of the struct, with stand-in parameters.
        let mut restricted: Vec<(Sym, ast::Expr)> = Vec::new();

        crate::ide::for_header_types(&header, &mut |e| {
            if let ast::ExprKind::PolyRestricted {
                name,
                restriction,
                ..
            } = &e.kind
            {
                restricted.push((*name, (**restriction).clone()));
            }
        });
        let mut typed: Vec<(Sym, TypeId)> = Vec::new();

        for call in &struct_args {
            let ast::ExprKind::Call {
                callee,
                args,
                ..
            } = &call.kind
            else {
                continue;
            };
            let Ok(Operand::PolyStruct(ps)) = self.check_expr_no_emit(scope, callee) else {
                continue;
            };

            for (i, arg) in args.iter().enumerate() {
                if let ast::ExprKind::PolyVar {
                    name, ..
                } = &arg.value.kind
                    && let Some(ty) = self.poly_struct_param_type(ps, i, arg.name.map(|n| n.name))
                {
                    typed.push((*name, ty));
                }
            }
        }

        let binders = self.poly_binders(&header);
        let mut out: Vec<(Sym, Value, TypeId)> = Vec::new();

        for (name, at) in binders {
            let typed = typed
                .iter()
                .find(|(n, _)| *n == name)
                .map(|&(_, t)| (t, self.ty.types.kind(self.ty.types.repr(t)).clone()));

            if sizes.contains(&name) {
                out.push((name, Value::Int(1), TypeId::S64));
            } else if let Some((
                ty,
                TypeKind::Int {
                    ..
                },
            )) = typed
            {
                // Large enough for the members a small size hides (`r3c3` of a 4x4 matrix).
                out.push((name, Value::Int(4), ty));
            } else if let Some(t) = restricted
                .iter()
                .find(|(n, _)| *n == name)
                .and_then(|(_, r)| self.ide_sketch_restricted(scope, r, at))
            {
                out.push((name, Value::Type(t), TypeId::TYPE));
            } else {
                let t = self.ide_stand_in(name, at, scope);

                out.push((name, Value::Type(t), TypeId::TYPE));
            }
        }

        // `v: Vec2` with `Vec2` polymorphic: a call binds `Vec2` to the argument's instance.
        for param in &header.params {
            let Some(mut ty) = param.ty.as_ref() else {
                continue;
            };

            if procs::has_poly(ty) {
                continue;
            }

            while let ast::ExprKind::Unary(_, e)
            | ast::ExprKind::ArrayType {
                elem: e, ..
            }
            | ast::ExprKind::TypeDirective {
                ty: e, ..
            } = &ty.kind
            {
                ty = e;
            }

            if let ast::ExprKind::Ident(name, _) = ty.kind
                && !out.iter().any(|(n, ..)| *n == name)
                && let Some(t) = self.ide_sketch_restricted(scope, ty, ty.span)
            {
                out.push((name, Value::Type(t), TypeId::TYPE));
            }
        }

        for param in &header.params {
            let Some(name) = param.name.filter(|_| param.baked) else {
                continue;
            };

            if param.variadic {
                return None;
            }

            if out.iter().any(|(n, ..)| *n == name.name) {
                continue;
            }

            if let Some(d) = &param.default
                && let Ok((v, t)) = self.baked_default(scope, param, d, &out, name.span)
            {
                out.push((name.name, v, t));
                continue;
            }

            let param_ty = param.ty.as_ref()?;
            // `$handler: $H`: of the type the sketch binds `H` to.
            let bound = match &param_ty.kind {
                ast::ExprKind::PolyVar {
                    name, ..
                } => out.iter().find_map(|(n, v, _)| match v {
                    Value::Type(t) if n == name => Some(*t),
                    _ => None,
                }),
                _ => None,
            };
            let ty = match bound {
                Some(t) => t,
                None => self.eval_type(scope, param_ty).ok()?,
            };
            let value = self.ide_stand_in_value(ty, 0, name.name, name.span, scope)?;

            out.push((name.name, value, ty));
        }

        Some(out)
    }

    /// The value a sketch binds a parameter of type `ty` to (`int` for an integer or an enum),
    /// or `None` when none can stand in for it.
    fn ide_stand_in_value(
        &mut self,
        ty: TypeId,
        int: i128,
        name: Sym,
        span: Span,
        scope: ScopeId,
    ) -> Option<Value> {
        Some(match self.ty.types.kind(self.ty.types.repr(ty)) {
            TypeKind::Type => Value::Type(self.ide_stand_in(name, span, scope)),
            TypeKind::Int {
                ..
            }
            | TypeKind::Enum(_) => Value::Int(int),
            TypeKind::Float {
                ..
            } => Value::float(0.0),
            TypeKind::Bool => Value::Bool(false),
            TypeKind::String => Value::String(Arc::from(&b""[..])),
            TypeKind::Pointer(_) => Value::Null,
            // `$handler: $H`: a value of a stand-in type is its (empty) zero.
            _ if self.is_stand_in(ty) => Value::Bytes(Arc::new(
                crate::sema::value::Aggregate::zeroed(0, span).ok()?,
            )),
            _ => return None,
        })
    }

    /// An instance of the polymorphic struct `restriction` names, its type parameters
    /// stand-ins and its integer ones 4.
    fn ide_sketch_restricted(
        &mut self,
        scope: ScopeId,
        restriction: &ast::Expr,
        span: Span,
    ) -> Option<TypeId> {
        let Ok(Operand::PolyStruct(ps)) = self.check_expr_no_emit(scope, restriction) else {
            return None;
        };
        self.ide_sketch_struct_instance(ps, scope, span)
    }

    /// An instance of the polymorphic struct `ps`, its type parameters stand-ins, its integer
    /// ones 4 and the others zero; `None` when a parameter has no stand-in or the instance fails.
    fn ide_sketch_struct_instance(
        &mut self,
        ps: PolyStructId,
        scope: ScopeId,
        span: Span,
    ) -> Option<TypeId> {
        let lit = self.ty.poly_structs[ps.0 as usize].lit.clone();
        let mut args: Vec<(Option<Sym>, Operand)> = Vec::new();

        for (i, param) in lit.params.iter().enumerate() {
            let name = param.name?;

            if param.variadic || param.default.is_some() {
                continue;
            }

            let ty = self.poly_struct_param_type(ps, i, None)?;
            let op = match self.ide_stand_in_value(ty, 4, name.name, name.span, scope)? {
                Value::Type(t) => Operand::Type(t),
                value => Operand::Const {
                    ty,
                    value,
                    untyped: false,
                    origin: Origin::Computed,
                },
            };

            args.push((Some(name.name), op));
        }

        let t = self.instantiate_struct(ps, args, span).ok()?;
        // Fields are resolved when the layout is first needed.
        let _ = self.size_of(t, span);

        Some(t)
    }

    /// Check a sketch of every polymorphic struct of the recorded files that has no instance
    /// laid out (one only pointed at has no facts of its members), so its parameters and the uses of them in its body have the facts an instance gives.
    fn ide_sketch_structs(&mut self) {
        for i in 0..self.ty.poly_structs.len() {
            let ps = PolyStructId(i as u32);
            let p = &self.ty.poly_structs[i];
            let (file, scope) = (p.lit.span.file, p.scope);

            if p.origin.is_some()
                || p.instances.values().any(|&t| {
                    self.ty.types.as_struct(t).is_some_and(|s| {
                        self.ty.types.struct_info(s).layout != LayoutState::Pending
                    })
                })
                || p.lit.params.is_empty()
                || self.inside_instance(scope)
                || !self.ide_wants_pub(file)
            {
                continue;
            }

            let span = self.ty.poly_structs[i].lit.span;
            let errors = self.ed.error_mark();
            let (warnings, deferred) = (self.diag.warnings.len(), self.diag.deferred_errors.len());
            let refs = self.ide_ref_mark();
            let checked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                self.ide_sketch_struct_instance(ps, scope, span)
            }));

            self.ed.forget_errors(errors);
            self.ide_drop_runaway(refs);

            self.diag.warnings.truncate(warnings);
            self.diag.deferred_errors.truncate(deferred);

            if checked.is_err() {
                break;
            }
        }
    }

    /// An empty struct named `name`, standing in for whatever type a call would bind.
    fn ide_stand_in(&mut self, name: Sym, span: Span, scope: ScopeId) -> TypeId {
        let lit = Arc::new(ast::StructLit {
            id: ast::AstId::fresh(),
            kind: ast::StructKind::Struct,
            params: Vec::new(),
            body: Vec::new(),
            flags: crate::ast::StructFlags::default(),
            tag: None,
            modify: Vec::new(),
            notes: Vec::new(),
            span,
        });
        let t = self.new_struct_type(name, lit, scope, Vec::new(), None);

        if let Some(ide) = self.ed.facts_mut() {
            ide.stand_ins.insert(ide.owner, t);
        }

        t
    }
}

impl Compiler {
    /// A call in a sketch would instantiate a polymorph with a stand-in. Only its signature is
    /// made (so the call has the caller's own `T` in its types): each member of a stand-in is a
    /// new stand-in, so checking bodies of polymorphs calling each other would not end.
    pub(crate) fn ide_sketch_refuses(&self, bindings: &[(Sym, Value, TypeId)]) -> bool {
        self.ed
            .facts()
            .is_some_and(|ide| ide.sketching && !ide.sketch_root)
            && bindings.iter().any(|(_, v, _)| match v {
                Value::Type(t) => self.mentions_stand_in(*t),
                _ => false,
            })
    }

    /// `ty` is a stand-in, or a pointer to or array of one.
    fn mentions_stand_in(&self, ty: TypeId) -> bool {
        let mut t = ty;

        for _ in 0..8 {
            if self.is_stand_in(t) {
                return true;
            }

            t = match self.ty.types.kind(t) {
                TypeKind::Array {
                    elem, ..
                } => *elem,
                TypeKind::Pointer(p) => *p,
                _ => return false,
            };
        }

        false
    }

    /// Whether a sketch made up any stand-in type.
    pub(crate) fn has_stand_ins(&self) -> bool {
        self.ed.facts().is_some_and(|ide| !ide.stand_ins.is_empty())
    }

    /// `ty` (or what it points to) is a sketch's stand-in type.
    pub(crate) fn is_stand_in(&self, ty: TypeId) -> bool {
        let Some(ide) = self.ed.facts().filter(|ide| !ide.stand_ins.is_empty()) else {
            return false;
        };
        let mut t = ty;

        for _ in 0..8 {
            if ide.stand_ins.contains(&t) {
                return true;
            }

            match self.ty.types.pointee(t) {
                Some(p) => t = p,
                None => return false,
            }
        }

        false
    }

    /// A runtime value of type `ty`. Only a sketch makes one up: its code never runs.
    pub(crate) fn ide_sketch_value(&mut self, f: &mut FnCtx, ty: TypeId, span: Span) -> Operand {
        let size = self.size_of(ty, span).unwrap_or(8).max(1);

        Operand::Place {
            ty,
            addr: f.b.alloca(size, 8),
        }
    }

    /// Note the type of an expression a sketch checked.
    pub(crate) fn ide_note_sketch_type(&mut self, span: Span, op: &Operand) {
        let ty = match op {
            Operand::Type(_) | Operand::Procs(_) | Operand::Module(_) | Operand::Void => return,
            other => other.ty(),
        };

        if let Some(ide) = self.ed.facts_mut() {
            ide.sketch_types.insert(span, ty);
        }
    }

    /// In a sketch, the value of `expr`, which failed. Its operands are checked first, for
    /// their facts, if the failure came before them (once: an operand that failed is not
    /// checked again, or each enclosing expression would check it anew). When one has a stand-in type, a member of
    /// it is a stand-in named after it, a comparison is a `bool` and any other operation takes
    /// the type of an operand, preferring one that is not a stand-in.
    pub(crate) fn ide_sketch_recover(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        expr: &ast::Expr,
    ) -> Option<Operand> {
        use ast::ExprKind as E;
        let children: Vec<&ast::Expr> = match &expr.kind {
            E::Member(base, ..) => vec![base],
            E::Index(base, index) => vec![base, index],
            E::Call {
                callee,
                args,
                ..
            } => std::iter::once(&**callee)
                .chain(args.iter().map(|a| &a.value))
                .collect(),
            E::Binary(_, a, b) => vec![a, b],
            E::Unary(_, a) => vec![a],
            E::Cast {
                value, ..
            } => vec![value],
            E::Ifx {
                cond,
                then_value,
                else_value,
                ..
            } => std::iter::once(&**cond)
                .chain(then_value.as_deref())
                .chain(else_value.as_deref())
                .collect(),
            E::StructLit {
                fields, ..
            } => fields.iter().map(|a| &a.value).collect(),
            E::ArrayLit {
                elems, ..
            } => elems.iter().collect(),
            _ => return None,
        };
        // Outside a sketch nothing recorded the operands' types: check them here, once.
        let mut checked: HashMap<Span, TypeId> = HashMap::default();
        let sketching = self.ed.sketching();

        for child in &children {
            let tried = sketching
                && self
                    .ed
                    .facts()
                    .is_some_and(|ide| ide.sketch_tried.contains(&child.span));
            let failed = self
                .ed
                .facts()
                .is_some_and(|ide| ide.failed_exprs.contains_key(&child.span));

            if !tried
                && !failed
                && let Ok(op) = self.check_expr(f, scope, child, None)
                && !sketching
                && !matches!(
                    op,
                    Operand::Type(_) | Operand::Procs(_) | Operand::Module(_) | Operand::Void
                )
            {
                checked.insert(child.span, op.ty());
            }
        }

        let ty_of = |c: &Self, e: &ast::Expr| {
            checked.get(&e.span).copied().or_else(|| {
                c.ed.facts()
                    .and_then(|ide| ide.sketch_types.get(&e.span).copied())
            })
        };
        let loose = |c: &Self, e: &ast::Expr| ty_of(c, e).filter(|&t| c.is_stand_in(t));
        let span = expr.span;
        let ty = match &expr.kind {
            E::Member(base, member, _) => {
                let base_ty = loose(self, base)?;
                let ty = self.ide_stand_in_member(base_ty, member.name, member.span);

                self.ide_note_member_ref(member.span, member.name, ty);
                ty
            }
            E::Index(base, _) => {
                let base_ty = loose(self, base)?;
                self.ide_stand_in_member(base_ty, Sym::intern("[]"), span)
            }
            E::Call {
                callee, ..
            } => {
                let callee_ty = loose(self, callee)?;
                self.ide_stand_in_member(callee_ty, Sym::intern("()"), span)
            }
            E::Binary(op, a, b) => {
                use ast::BinOp as B;
                loose(self, a).or_else(|| loose(self, b))?;

                if matches!(
                    op,
                    B::Eq | B::Ne | B::Lt | B::Le | B::Gt | B::Ge | B::And | B::Or
                ) {
                    TypeId::BOOL
                } else {
                    [a, b]
                        .into_iter()
                        .filter_map(|e| ty_of(self, e))
                        .find(|&t| !self.is_stand_in(t))
                        .or_else(|| loose(self, a))
                        .or_else(|| loose(self, b))?
                }
            }
            E::Unary(ast::UnOp::Not, a) => {
                loose(self, a)?;
                TypeId::BOOL
            }
            E::Unary(_, a) => loose(self, a)?,
            E::Cast {
                ty: Some(ty),
                value,
                ..
            } => {
                loose(self, value)?;
                self.eval_type(scope, ty).ok()?
            }
            E::Ifx {
                then_value,
                else_value,
                ..
            } => {
                let values = then_value.iter().chain(else_value).map(|e| ty_of(self, e));
                let values: Vec<TypeId> = values.flatten().collect();

                // Like every other arm, only a stand-in is the reason to recover: an `ifx`
                // that fails on its own (an unknown name in a branch) keeps its error.
                if !values.iter().any(|&t| self.is_stand_in(t)) {
                    return None;
                }

                values
                    .iter()
                    .copied()
                    .find(|&t| !self.is_stand_in(t))
                    .or_else(|| values.iter().copied().find(|&t| self.is_stand_in(t)))?
            }
            _ => return None,
        };

        Some(self.ide_sketch_value(f, ty, span))
    }

    /// The stand-in for member `name` of stand-in `base`, named `T.name`.
    pub(crate) fn ide_stand_in_member(&mut self, base: TypeId, name: Sym, span: Span) -> TypeId {
        let base = self
            .ty
            .types
            .pointee(base)
            .filter(|_| !self.ide_is_own_stand_in(base))
            .unwrap_or(base);

        if let Some(t) = self
            .ed
            .facts()
            .and_then(|ide| ide.stand_in_member(base, name))
        {
            if let Some(ide) = self.ed.facts_mut() {
                ide.note_stand_in_member(base, name, t);
            }

            return t;
        }

        let full = if name.as_str() == "[]" || name.as_str() == "()" {
            format!("{}{}", self.ty.types.name(base), name.as_str())
        } else {
            format!("{}.{}", self.ty.types.name(base), name.as_str())
        };
        let scope = self.ns.root_scope;
        let t = self.ide_stand_in(Sym::intern(&full), span, scope);

        if let Some(ide) = self.ed.facts_mut() {
            ide.note_stand_in_member(base, name, t);
        }

        t
    }

    pub(super) fn ide_is_own_stand_in(&self, ty: TypeId) -> bool {
        self.ed
            .facts()
            .is_some_and(|ide| ide.stand_ins.contains(&ty))
    }
}

impl Compiler {
    /// A local declaration of a sketch failed: declare the names it did not, as its type or a
    /// stand-in `?`, so the statements after it still know them.
    pub(crate) fn ide_sketch_declare(&mut self, f: &mut FnCtx, scope: ScopeId, decl: &ast::Decl) {
        if decl.kind != ast::DeclKind::Var || decl.backtick {
            return;
        }

        let ty = if let Some(Ok(ty)) = decl.ty.as_ref().map(|t| self.eval_type(scope, t)) {
            ty
        } else {
            let root = self.ns.root_scope;
            self.ide_stand_in(Sym::intern("?"), decl.span, root)
        };
        let depth = self.scope(scope).proc_depth;

        for name in &decl.names {
            if name.name.as_str() == "_" || self.declares_local(scope, name.name) {
                continue;
            }

            let Operand::Place {
                addr, ..
            } = self.ide_sketch_value(f, ty, name.span)
            else {
                continue;
            };

            let id = self.add_entity(
                scope,
                name.name,
                name.span,
                scope::EntityKind::Local {
                    ty,
                    addr,
                    depth,
                },
                false,
            );

            if let Some(ide) = self.ed.facts_mut()
                && ide.lint
                && ide.owner != crate::ide::Owner::Top
            {
                ide.failed_locals.insert(ide.owner, id);
            }
        }
    }
}
