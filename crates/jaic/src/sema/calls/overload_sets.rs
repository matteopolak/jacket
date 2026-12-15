//! What a call needs to know about every procedure of a large overload set, worked out once for
//! the set instead of by each call.
//!
//! A set of a few hundred procedures sharing a name would cost each call a look at every member:
//! which parameters take `Code` or are `#discard`ed, which float type they ask for, and which of
//! them can take the first argument at all. A set shorter than [`LARGE_OVERLOAD_SET`] is looked at
//! member by member, as there is nothing to save.
//!
//! The first argument narrows the set: a struct converts only to its own type and to the types of
//! its `#as` and `using` members, so only the procedures whose first parameter is one of those can
//! take it. Procedures whose first parameter is of any other kind are always matched.
use std::sync::Arc;

use super::CallArg;
use crate::fxhash::{HashMap, HashSet};
use crate::sema::lower::Operand;
use crate::sema::{Compiler, ProcId, Span, Sym, TypeId, ast};
use crate::types::{ArrayKind, TypeKind};

/// Sets of this many procedures are summarized, and are resolved once, not by every call.
pub(in crate::sema) const LARGE_OVERLOAD_SET: usize = 16;

/// A fact about the parameter an argument lands on, for the members of a set taken together:
/// true when any member has it there.
#[derive(Default)]
struct ParamFlags {
    /// By position.
    at: Vec<bool>,
    /// By name.
    named: HashSet<Sym>,
}

impl ParamFlags {
    fn add(&mut self, position: usize, name: Option<Sym>) {
        if self.at.len() <= position {
            self.at.resize(position + 1, false);
        }

        self.at[position] = true;
        self.named.extend(name);
    }

    /// Whether the parameter that argument `position` (or the one named `name`) lands on has it.
    fn of(&self, position: usize, name: Option<Sym>) -> bool {
        match name {
            Some(name) => self.named.contains(&name),
            None => self.at.get(position).copied().unwrap_or(false),
        }
    }
}

/// The float type the members of a set ask of an argument: one type when they agree, `float32`
/// when they differ.
#[derive(Default)]
struct FloatHints {
    at: Vec<Option<TypeId>>,
    named: HashMap<Sym, TypeId>,
    /// Whether any member had a signature to ask.
    any: bool,
}

fn merge_hint(have: &mut Option<TypeId>, ty: TypeId) {
    *have = match *have {
        Some(have) if have != ty => Some(TypeId::F32),
        _ => Some(ty),
    };
}

/// An overload set seen as a whole. Positions are indexes into the set.
pub(in crate::sema) struct OverloadSet {
    /// Procedures whose first parameter is not a plain struct type, in set order.
    open: Vec<u32>,
    /// Procedures whose first parameter is the struct type, in set order.
    by_struct: HashMap<TypeId, Vec<u32>>,
    /// Parameters declared `#discard`.
    discard: ParamFlags,
    /// Whether a parameter defaults to the caller's code.
    wants_caller_code: bool,
    /// Parameters declared with the type `Code`; `None` while a parameter's type name is still
    /// unresolved.
    code: Option<ParamFlags>,
    /// The float types asked for; `None` while a member's signature cannot be resolved.
    floats: Option<FloatHints>,
}

impl OverloadSet {
    /// Whether everything is known, so the set never needs working out again.
    fn complete(&self) -> bool {
        self.code.is_some() && self.floats.is_some()
    }
}

impl Compiler {
    /// The summary of the set `procs`, worked out the first time the set is asked for, or `None`
    /// for a set too short to be worth one.
    pub(super) fn overload_set(&mut self, procs: &[ProcId]) -> Option<Arc<OverloadSet>> {
        if procs.len() < LARGE_OVERLOAD_SET {
            return None;
        }

        if let Some(set) = self.caches.overload_sets.get(procs)
            && set.complete()
        {
            return Some(set);
        }

        let set = Arc::new(self.summarize(procs));

        self.caches.overload_sets.insert(procs, set.clone());
        Some(set)
    }

    fn summarize(&mut self, procs: &[ProcId]) -> OverloadSet {
        let mut set = OverloadSet {
            open: Vec::new(),
            by_struct: HashMap::default(),
            discard: ParamFlags::default(),
            wants_caller_code: false,
            code: Some(ParamFlags::default()),
            floats: Some(FloatHints::default()),
        };

        for (at, &proc) in procs.iter().enumerate() {
            let at = at as u32;

            match self.plain_struct_first_param(proc) {
                Some(ty) => set.by_struct.entry(ty).or_default().push(at),
                None => set.open.push(at),
            }

            let lit = self.proc(proc).lit.clone();

            for (i, param) in lit.header.params.iter().enumerate() {
                let name = param.name.map(|n| n.name);

                if param.discard {
                    set.discard.add(i, name);
                }

                if param
                    .default
                    .as_ref()
                    .is_some_and(|d| matches!(d.kind, ast::ExprKind::CallerCode))
                {
                    set.wants_caller_code = true;
                }

                match self.param_code_known(proc, param) {
                    Some(true) => {
                        if let Some(code) = &mut set.code {
                            code.add(i, name);
                        }
                    }
                    Some(false) => {}
                    None => set.code = None,
                }
            }

            self.summarize_floats(proc, &mut set.floats);
        }

        set
    }

    /// Adds the float types `proc` asks for to `floats`, or gives them up when its signature
    /// cannot be resolved yet.
    fn summarize_floats(&mut self, proc: ProcId, floats: &mut Option<FloatHints>) {
        let Some(hints) = floats else {
            return;
        };

        if self.proc(proc).is_macro || self.proc(proc).is_poly {
            return;
        }

        let span = self.proc(proc).span;
        let Ok(sig) = self.signature(proc, span) else {
            *floats = None;
            return;
        };

        hints.any = true;

        for (i, param) in sig.params.iter().enumerate() {
            if param.discard {
                continue;
            }

            let ty = match self.ty.types.kind(param.ty) {
                TypeKind::Array {
                    elem,
                    kind: ArrayKind::View,
                } if param.variadic => *elem,
                _ => param.ty,
            };

            if !self.ty.types.is_float(ty) {
                continue;
            }

            if hints.at.len() <= i {
                hints.at.resize(i + 1, None);
            }

            merge_hint(&mut hints.at[i], ty);

            if let Some(name) = param.name {
                let mut have = hints.named.get(&name).copied();

                merge_hint(&mut have, ty);
                hints.named.extend(have.map(|ty| (name, ty)));
            }
        }
    }

    /// For each of `args`, whether a member of `procs` takes it as a `#discard` parameter.
    pub(super) fn discarded_args(
        &mut self,
        set: Option<&OverloadSet>,
        procs: &[ProcId],
        args: &[ast::Arg],
    ) -> Vec<bool> {
        if let Some(set) = set {
            return args
                .iter()
                .enumerate()
                .map(|(i, arg)| set.discard.of(i, arg.name.map(|n| n.name)))
                .collect();
        }

        args.iter()
            .enumerate()
            .map(|(i, arg)| {
                procs.iter().any(|&p| {
                    let params = &self.proc(p).lit.header.params;
                    let param = match arg.name {
                        Some(n) => params
                            .iter()
                            .find(|p| p.name.map(|pn| pn.name) == Some(n.name)),
                        None => params.get(i),
                    };

                    param.is_some_and(|p| p.discard)
                })
            })
            .collect()
    }

    /// For each of `args`, whether a member of `procs` takes it as a `Code` parameter: it is code,
    /// not a value, so it is not checked before the call is resolved.
    pub(super) fn macro_code_args(
        &mut self,
        set: Option<&OverloadSet>,
        procs: &[ProcId],
        args: &[ast::Arg],
    ) -> Vec<bool> {
        if let Some(set) = set
            && let Some(code) = &set.code
        {
            return args
                .iter()
                .enumerate()
                .map(|(i, arg)| code.of(i, arg.name.map(|n| n.name)))
                .collect();
        }

        let mut code = Vec::with_capacity(args.len());

        for (i, arg) in args.iter().enumerate() {
            let mut takes_code = false;

            for &p in procs {
                let lit = self.proc(p).lit.clone();
                let params = &lit.header.params;
                let param = match arg.name {
                    Some(n) => params
                        .iter()
                        .find(|p| p.name.map(|pn| pn.name) == Some(n.name)),
                    None => params.get(i),
                };

                if let Some(param) = param
                    && self.param_is_code(p, param)
                {
                    takes_code = true;
                    break;
                }
            }

            code.push(takes_code);
        }

        code
    }

    /// Whether a member of `procs` has a parameter that defaults to the caller's code.
    pub(super) fn wants_caller_code(&self, set: Option<&OverloadSet>, procs: &[ProcId]) -> bool {
        if let Some(set) = set {
            return set.wants_caller_code;
        }

        procs.iter().any(|&p| {
            self.proc(p).lit.header.params.iter().any(|p| {
                p.default
                    .as_ref()
                    .is_some_and(|d| matches!(d.kind, ast::ExprKind::CallerCode))
            })
        })
    }

    /// The float type each of `args` is asked for by the members of `procs`, `None` where they ask
    /// for none, and empty when nothing is asked of any.
    pub(super) fn set_float_hints(
        set: Option<&OverloadSet>,
        args: &[ast::Arg],
    ) -> Option<Vec<Option<TypeId>>> {
        let floats = set?.floats.as_ref()?;

        if !floats.any {
            return Some(Vec::new());
        }

        Some(
            args.iter()
                .enumerate()
                .map(|(i, arg)| match arg.name {
                    Some(n) => floats.named.get(&n.name).copied(),
                    None => floats.at.get(i).copied().flatten(),
                })
                .collect(),
        )
    }

    /// The procedures of `procs` that can take `args`, in set order, when that is fewer than all of
    /// them and every other procedure is certain to reject `args`; `None` when `procs` must all be
    /// matched.
    pub(super) fn narrow_overloads(
        &mut self,
        procs: &[ProcId],
        args: &[CallArg],
    ) -> Option<Vec<ProcId>> {
        if procs.len() < LARGE_OVERLOAD_SET || self.has_stand_ins() {
            return None;
        }

        let first = args.first()?;

        if first.name.is_some() || first.spread {
            return None;
        }

        // A typed value; a literal that adapts to its parameter has no type to rule procedures out by.
        let Some(
            Operand::Value {
                ty, ..
            }
            | Operand::Place {
                ty, ..
            }
            | Operand::Const {
                ty,
                untyped: false,
                ..
            },
        ) = &first.op
        else {
            return None;
        };
        let targets = self.struct_conversion_targets(*ty)?;
        let set = self.overload_set(procs)?;
        let mut at: Vec<u32> = set.open.clone();

        for target in targets {
            at.extend(set.by_struct.get(&target).into_iter().flatten());
        }

        at.sort_unstable();

        // Nothing is ruled out when every procedure stays.
        (at.len() < procs.len()).then(|| at.into_iter().map(|i| procs[i as usize]).collect())
    }

    /// `ty` and the types of the members it converts to, when it is a struct that can be laid out.
    fn struct_conversion_targets(&mut self, ty: TypeId) -> Option<Vec<TypeId>> {
        let TypeKind::Struct(_) = self.ty.types.kind(ty) else {
            return None;
        };
        let mut seen = HashSet::default();
        let mut found = Vec::new();
        let mut next = vec![ty];

        while let Some(ty) = next.pop() {
            if !seen.insert(ty) {
                continue;
            }

            found.push(ty);

            let Some(s) = self.ty.types.as_struct(ty) else {
                continue;
            };

            self.layout_struct(s, Span::NONE).ok()?;
            next.extend(
                self.ty
                    .types
                    .struct_info(s)
                    .fields
                    .iter()
                    .filter(|field| field.converts())
                    .map(|field| field.ty),
            );
        }

        Some(found)
    }

    /// The struct type `proc` takes as its first parameter, when it is an ordinary procedure with
    /// one that matches nothing but that type and its members.
    fn plain_struct_first_param(&mut self, proc: ProcId) -> Option<TypeId> {
        let p = self.proc(proc);

        if p.is_poly || p.is_macro {
            return None;
        }

        let header = &p.lit.header;

        if header
            .params
            .iter()
            .any(|param| param.baked || param.auto_bake || param.variadic)
        {
            return None;
        }

        let span = p.span;
        let sig = self.signature(proc, span).ok()?;
        let ty = sig.params.first()?.ty;

        matches!(self.ty.types.kind(ty), TypeKind::Struct(_)).then_some(ty)
    }
}
