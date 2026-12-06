//! Float locals declared from an untyped constant (`x := 0.1;`) take the float type their uses
//! ask for.
//!
//! The type of a local has to be known where it is declared, but what asks for a type comes
//! after: `takes_float32(x)`, `x = y` with a `float64` `y`, `x * y`, `return x`. So a body is
//! lowered with each such local at the type its digits give it while the uses are collected, and
//! lowered again, with the type the first use asked for, when that differs
//! (`Compiler::lower_body_code`). The first use decides: a later use that needs another type
//! converts as it would for any other variable, so a narrower one is rejected, and a wider one
//! widens.
//!
//! A use asks for a type when it needs a float of that type: an argument of a procedure that has
//! one declaration and no `$` parameters, a conversion to a typed float (assignment, return,
//! initializer), a store of a typed float into the local, an operation with a typed float, and
//! taking the address (which asks for the type the local has).
use std::cell::RefCell;
use std::rc::Rc;

use super::lower::{FnCtx, Operand};
use super::{Compiler, TypeId, Value, ast};
use crate::fxhash::HashMap;
use crate::ir::Val;

/// A local declaration: the declaration and the index of the name in it.
pub(in crate::sema) type LocalKey = (ast::AstId, usize);

/// What one lowering of a body learned about its locals declared from untyped float constants.
#[derive(Default)]
pub(in crate::sema) struct FloatLocals {
    /// The types an earlier lowering of this body settled.
    decided: HashMap<LocalKey, TypeId>,
    /// The locals still looking for a type, by the address of their storage.
    open: HashMap<Val, LocalKey>,
    /// Values read from an open local ahead of its use (`f(x, g())` reads `x` first).
    read: HashMap<Val, LocalKey>,
    /// The type each open local had in this lowering, and whether its value fits `float32`: a
    /// constant with more digits than that holds is rounded only by an explicit cast.
    defaults: HashMap<LocalKey, (TypeId, bool)>,
    /// The type the first use of each local asked for.
    asked: HashMap<LocalKey, TypeId>,
}

/// The state a body's lowerings share, which the `FnCtx` of each of them holds.
pub(in crate::sema) type SharedFloatLocals = Rc<RefCell<FloatLocals>>;

impl FloatLocals {
    /// The state for a lowering of a body that earlier lowerings settled the types in `decided` for.
    pub(in crate::sema) fn new(decided: HashMap<LocalKey, TypeId>) -> SharedFloatLocals {
        Rc::new(RefCell::new(Self {
            decided,
            ..Self::default()
        }))
    }

    /// The type an earlier lowering settled for `key`.
    pub(in crate::sema) fn decided(&self, key: LocalKey) -> Option<TypeId> {
        self.decided.get(&key).copied()
    }

    /// Start collecting the uses of the local `key` of type `ty`, stored at `addr`.
    pub(in crate::sema) fn open(&mut self, key: LocalKey, addr: Val, ty: TypeId, narrow: bool) {
        self.open.insert(addr, key);
        self.defaults.insert(key, (ty, narrow));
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

    fn ask(&mut self, key: LocalKey, ty: TypeId) {
        self.asked.entry(key).or_insert(ty);
    }

    /// The types to lower the body with next, when this lowering had a local at a type its first
    /// use did not ask for; `None` when none differs and the lowering stands.
    pub(in crate::sema) fn settle(&self) -> Option<HashMap<LocalKey, TypeId>> {
        let mut next = self.decided.clone();
        let mut changed = false;

        for (&key, &asked) in &self.asked {
            let (default, narrow) = self.defaults[&key];
            let ty = if narrow || asked != TypeId::F32 {
                asked
            } else {
                default
            };

            changed |= ty != default;
            next.insert(key, ty);
        }

        changed.then_some(next)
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
                && locals.key_of(other).is_none()
                && let Some(key) = locals.key_of(local)
            {
                locals.ask(key, ty);
            }
        }
    }

    /// The address of `place` is taken: a float local there keeps the type it has, as the pointer
    /// type is made from it.
    pub(in crate::sema) fn note_float_address(&self, f: &FnCtx, place: &Operand) {
        let Some(mut locals) = self.float_locals(f) else {
            return;
        };

        if let Some(key) = locals.key_of(place) {
            let (ty, _) = locals.defaults[&key];

            locals.ask(key, ty);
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
