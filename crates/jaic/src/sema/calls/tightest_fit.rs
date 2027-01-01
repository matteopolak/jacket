//! Between overloads that convert the arguments equally well, an untyped integer goes to the
//! tightest parameter that holds it: `10` to `u16` over `u64`, `68000` to `u64`.
//!
//! One candidate is tighter than another when no literal argument gets a wider parameter from it
//! and at least one gets a narrower one. Candidates that are each tighter somewhere stay tied.
use super::{CallArg, Candidate, OwnType};
use crate::sema::convert::int_constant_fits;
use crate::sema::lower::{Operand, Origin};
use crate::sema::{Compiler, Result, ScopeId, Span, TypeId, Value};
use crate::types::TypeKind;

/// The value of an argument that is an integer with no type of its own, with or without `xx`.
fn untyped_integer(arg: &CallArg) -> Option<i128> {
    let op = match &arg.own {
        OwnType::AutoCast(value) => Some(value),
        _ => arg.op.as_ref(),
    };

    match op {
        Some(Operand::Const {
            value: Value::Int(v),
            untyped: true,
            origin,
            ..
        }) if !matches!(origin, Origin::Run | Origin::NamedRun | Origin::Unsigned(_)) => Some(*v),
        _ => None,
    }
}

impl Compiler {
    /// Drops from the tied candidates at the front of `best`, sorted, those another of them fits
    /// more tightly and is at least as near the call as.
    pub(super) fn drop_looser_fits(
        &mut self,
        best: &mut Vec<Candidate>,
        args: &[CallArg],
        scope: ScopeId,
        span: Span,
    ) -> Result<()> {
        if !args.iter().any(|arg| untyped_integer(arg).is_some()) {
            return Ok(());
        }

        let rank = self.candidate_rank(&best[0]);
        let tied = best
            .iter()
            .take_while(|c| self.candidate_rank(c) == rank)
            .count();
        let mut params = Vec::with_capacity(tied);

        for c in &best[..tied] {
            params.push(self.argument_types(c, args.len(), span)?);
        }

        let mut looser = vec![false; best.len()];

        for (b, slot) in looser.iter_mut().enumerate().take(tied) {
            for a in 0..tied {
                if a != b
                    && self.as_near(&best[a], &best[b], scope)
                    && self.fits_tighter((&best[a], &params[a]), (&best[b], &params[b]), args)
                {
                    *slot = true;
                    break;
                }
            }
        }

        let mut looser = looser.into_iter();

        best.retain(|_| !looser.next().unwrap_or(false));

        Ok(())
    }

    /// Whether `a` converts every argument as well as `b`, and holds the untyped integers in
    /// parameters no wider than `b`'s, at least one of them narrower.
    fn fits_tighter(
        &mut self,
        (a, a_params): (&Candidate, &[Option<TypeId>]),
        (b, b_params): (&Candidate, &[Option<TypeId>]),
        args: &[CallArg],
    ) -> bool {
        let mut narrower = false;

        for (arg, (&to_a, &to_b)) in args.iter().zip(a_params.iter().zip(b_params)) {
            if to_a == to_b {
                continue;
            }

            let (Some(to_a), Some(to_b)) = (to_a, to_b) else {
                return false;
            };
            let a_cost = self.arg_cost(arg, to_a, self.proc(a.proc).is_macro);
            let b_cost = self.arg_cost(arg, to_b, self.proc(b.proc).is_macro);

            if !matches!((a_cost, b_cost), (Ok(x), Ok(y)) if x == y) {
                return false;
            }

            let Some(value) = untyped_integer(arg) else {
                continue;
            };
            let (Some(a_bits), Some(b_bits)) = (
                self.holding_width(value, to_a),
                self.holding_width(value, to_b),
            ) else {
                return false;
            };

            if a_bits > b_bits {
                return false;
            }

            narrower |= a_bits < b_bits;
        }

        narrower
    }

    /// The width of the integer type `ty` when `value` is in its range. Enums, distinct types
    /// and a value that only fills the type's bits (`0xff` in an `s8`) have no width to compare.
    fn holding_width(&self, value: i128, ty: TypeId) -> Option<u8> {
        match *self.ty.types.kind(ty) {
            TypeKind::Int {
                bits,
                signed,
            } if int_constant_fits(value, bits, signed, false) => Some(bits),
            _ => None,
        }
    }

    /// Whether `a` may displace `b`: tightness does not overrule the preference for a
    /// declaration nearer the call.
    fn as_near(&self, a: &Candidate, b: &Candidate, scope: ScopeId) -> bool {
        let caller = self.scope(scope).module;
        let own = |c: &Candidate| self.scope(self.proc(c.proc).scope).module == caller;
        let file = self.file_scope_of(scope);
        let private =
            |c: &Candidate| self.proc(c.proc).scope == file && self.is_file_private(c.proc);
        let using = |c: &Candidate| !own(c) && self.brought_by_nearer_using(scope, c.proc);
        let together =
            self.shared_scope(a.proc) == self.shared_scope(b.proc) || (!own(a) && !own(b));

        together && (private(a) || !private(b)) && (using(a) || !using(b))
    }
}
