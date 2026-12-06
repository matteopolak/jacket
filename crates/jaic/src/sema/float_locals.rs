//! Float locals declared from an untyped constant (`x := 0.1;`) are `float64`, unless their uses
//! resolve them to `float32`.
//!
//! The type of a local has to be known where it is declared, but what asks for a type comes
//! after: `takes_float32(x)`, `x = y` with a `float32` `y`, `x * y`, `return x`. So a body is
//! lowered with each such local as `float32` (when its constant fits) while the uses are
//! collected, and lowered again with the type its uses resolve: `float32` for each local whose
//! uses all asked for it (`Compiler::lower_body_code`). A local with no use that asks, or with
//! uses that ask for different types, is `float64`; a `float32` use of it then needs a cast, as
//! for any `float64` variable. Starting from `float32` keeps what a local meets from asking for
//! `float64` just because the local was not resolved yet. A lowering repeats while it learns
//! something about a local; a local only moves to `float64`, so the lowerings end.
//!
//! A use asks for a type when it needs a float of that type: an argument of a procedure that has
//! one declaration and no `$` parameters, a conversion to a typed float (assignment, return,
//! initializer), a store of a typed float into the local, and an operation with a typed float.
//! Taking the address of a local asks for nothing by itself; the pointer goes where it is used,
//! and a parameter or variable of pointer type asks for the type it points to.
use std::cell::RefCell;
use std::rc::Rc;

use super::lower::{FnCtx, Operand};
use super::{Compiler, TypeId, Value, ast};
use crate::fxhash::{HashMap, HashSet};
use crate::ir::Val;

/// A local declaration: the declaration and the index of the name in it.
pub(in crate::sema) type LocalKey = (ast::AstId, usize);

/// The float types the uses of a local asked for.
#[derive(Clone, Copy, Default)]
pub(in crate::sema) struct Asked {
    /// Some use asked for `float32`.
    single: bool,
    /// Some use asked for another type.
    other: bool,
}

impl Asked {
    /// The type the uses resolve a local to: `float32` when every use asked for it and the
    /// constant fits it (a constant with more digits than `float32` holds is rounded only by an
    /// explicit cast), `float64` otherwise.
    fn resolved(self, fits_float32: bool) -> TypeId {
        if self.single && !self.other && fits_float32 {
            TypeId::F32
        } else {
            TypeId::F64
        }
    }
}

/// What the lowerings of a body learned about its locals declared from untyped float constants.
#[derive(Default)]
pub(in crate::sema) struct FloatLocals {
    /// What the uses asked, across the lowerings so far.
    asked: HashMap<LocalKey, Asked>,
    /// The locals looking for a type in this lowering, by the address of their storage.
    open: HashMap<Val, LocalKey>,
    /// Values read from an open local ahead of its use (`f(x, g())` reads `x` first).
    read: HashMap<Val, LocalKey>,
    /// Values computed from an open local (`x * 2.0 + 1.0`): they have its tentative type, so
    /// what they meet is no evidence of the type it should have.
    derived: HashSet<Val>,
    /// The type each local had in this lowering, and whether its constant fits `float32`.
    used: HashMap<LocalKey, (TypeId, bool)>,
}

/// The state a body's lowerings share, which the `FnCtx` of each of them holds.
pub(in crate::sema) type SharedFloatLocals = Rc<RefCell<FloatLocals>>;

impl FloatLocals {
    /// The state for a lowering of a body that earlier lowerings learned `asked` from.
    pub(in crate::sema) fn new(asked: HashMap<LocalKey, Asked>) -> SharedFloatLocals {
        Rc::new(RefCell::new(Self {
            asked,
            ..Self::default()
        }))
    }

    /// The type to declare `key` with, given the `default` its constant has: what the uses seen
    /// so far resolve it to, when any asked.
    pub(in crate::sema) fn declared_type(
        &self,
        key: LocalKey,
        default: TypeId,
        fits_float32: bool,
    ) -> TypeId {
        self.asked.get(&key).map_or(
            if fits_float32 {
                TypeId::F32
            } else {
                default
            },
            |asked| asked.resolved(fits_float32),
        )
    }

    /// Start collecting the uses of the local `key` of type `ty`, stored at `addr`.
    pub(in crate::sema) fn open(
        &mut self,
        key: LocalKey,
        addr: Val,
        ty: TypeId,
        fits_float32: bool,
    ) {
        self.open.insert(addr, key);
        self.used.insert(key, (ty, fits_float32));
    }

    fn key_of(&self, op: &Operand) -> Option<LocalKey> {
        match op {
            Operand::Place {
                addr, ..
            } => self.open.get(addr).copied(),
            Operand::Value {
                val, ..
            } => self.read.get(val).copied(),
            _ => None,
        }
    }

    /// Whether `op` is an open local or a value computed from one.
    fn derives(&self, op: &Operand) -> bool {
        self.key_of(op).is_some()
            || matches!(op, Operand::Value { val, .. } if self.derived.contains(val))
    }

    /// The open local `op` points to, when `op` is its address (`*x`).
    fn pointee_key_of(&self, op: &Operand) -> Option<LocalKey> {
        match op {
            Operand::Value {
                val, ..
            } => self.open.get(val).copied(),
            _ => None,
        }
    }

    fn ask(&mut self, key: LocalKey, ty: TypeId) {
        let asked = self.asked.entry(key).or_default();

        if ty == TypeId::F32 {
            asked.single = true;
        } else {
            asked.other = true;
        }
    }

    /// What to lower the body with next, when this lowering had a local at a type its uses now
    /// resolve differently; `None` when none differs and the lowering stands. Each round adds to
    /// what the uses asked, and a local only moves to `float64` once more, so rounds end.
    pub(in crate::sema) fn settle(&self) -> Option<HashMap<LocalKey, Asked>> {
        let changed = self.used.iter().any(|(key, &(ty, fits))| {
            self.asked
                .get(key)
                .map_or(TypeId::F64, |asked| asked.resolved(fits))
                != ty
        });

        changed.then(|| {
            // A local nothing asked of is `float64` from now on.
            let mut asked = self.asked.clone();

            for key in self.used.keys() {
                asked.entry(*key).or_default();
            }

            asked
        })
    }
}

/// Whether a constant has no type of its own yet and is a float: what makes a local a candidate.
pub(in crate::sema) fn is_untyped_float(op: &Operand) -> bool {
    matches!(
        op,
        Operand::Const {
            value: Value::Float(..),
            untyped: true,
            ..
        }
    )
}

impl Compiler {
    /// The collected uses of `f`'s locals, unless nothing is collecting (no candidate is open,
    /// or only the type of an expression is being checked).
    fn float_locals<'a>(&self, f: &'a FnCtx) -> Option<std::cell::RefMut<'a, FloatLocals>> {
        if !f.floats_open || f.type_only {
            return None;
        }

        Some(f.floats.as_ref()?.borrow_mut())
    }

    /// Whether a float local of `f` is looking for its type.
    pub(in crate::sema) fn has_open_float_locals(&self, f: &FnCtx) -> bool {
        self.float_locals(f).is_some()
    }

    /// Whether `op` reads a float local that is looking for its type.
    pub(in crate::sema) fn is_float_local(&self, f: &FnCtx, op: &Operand) -> bool {
        self.float_locals(f)
            .is_some_and(|locals| locals.key_of(op).is_some())
    }

    /// Whether `op` is the address of a float local that is looking for its type.
    pub(in crate::sema) fn is_float_local_address(&self, f: &FnCtx, op: &Operand) -> bool {
        self.float_locals(f)
            .is_some_and(|locals| locals.pointee_key_of(op).is_some())
    }

    /// `op` is used as a value of type `ty`: a float local it reads from is asked to have that type.
    pub(in crate::sema) fn note_float_use(&self, f: &FnCtx, op: &Operand, ty: TypeId) {
        let Some(mut locals) = self.float_locals(f) else {
            return;
        };
        let ty = self.ty.types.repr(ty);

        if self.ty.types.is_float(ty)
            && let Some(key) = locals.key_of(op)
        {
            locals.ask(key, ty);
        } else if let Some(pointee) = self.ty.types.pointee(ty)
            && let pointee = self.ty.types.repr(pointee)
            && self.ty.types.is_float(pointee)
            && let Some(key) = locals.pointee_key_of(op)
        {
            locals.ask(key, pointee);
        }
    }

    /// `lhs` and `rhs` are operands of one operation: a float local meeting a value that has a
    /// float type of its own is asked to have it.
    pub(in crate::sema) fn note_float_meeting(&self, f: &FnCtx, lhs: &Operand, rhs: &Operand) {
        let Some(mut locals) = self.float_locals(f) else {
            return;
        };

        for (local, other) in [(lhs, rhs), (rhs, lhs)] {
            let own = !matches!(
                other,
                Operand::Const {
                    untyped: true,
                    ..
                }
            );
            let ty = self.ty.types.repr(other.ty());

            if own
                && self.ty.types.is_float(ty)
                && !locals.derives(other)
                && let Some(key) = locals.key_of(local)
            {
                locals.ask(key, ty);
            }
        }
    }

    /// `result` is computed from `lhs` and `rhs`: it is derived from an open local if either is.
    pub(in crate::sema) fn note_float_derived(
        &self,
        f: &FnCtx,
        (lhs, rhs): (&Operand, &Operand),
        result: &Operand,
    ) {
        let Some(mut locals) = self.float_locals(f) else {
            return;
        };

        if let Operand::Value {
            val, ..
        } = result
            && (locals.derives(lhs) || locals.derives(rhs))
        {
            locals.derived.insert(*val);
        }
    }

    /// The scalar at `addr` was read into `val` before its use: the use sees `val`.
    pub(in crate::sema) fn note_float_read(&self, f: &FnCtx, addr: Val, val: Val) {
        let Some(mut locals) = self.float_locals(f) else {
            return;
        };

        if let Some(&key) = locals.open.get(&addr) {
            locals.read.insert(val, key);
        }
    }
}
