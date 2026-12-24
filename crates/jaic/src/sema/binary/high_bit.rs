//! A constant of type `s64` written with the high bit set (`0xFFFF_FFFF_FFFF_FFFF`) stands for two
//! numbers: the negative `s64` it reports to be, and the number written, which an unsigned type or
//! one wider than 64 bits takes. A constant computed from it (`C / 10`) has both too: the result of
//! the arithmetic in `s64`, and the result on the numbers written. The first is the constant's
//! value (a negative one kept as the number with its bits); the second, where it differs, travels
//! with it in [`Origin::Unsigned`], through every name it is given.
use crate::fxhash::HashMap;
use crate::sema::lower::{Operand, Origin};
use crate::sema::origin::Written;
use crate::sema::{TypeId, TypeState, Value};

const BITS: i128 = 1 << 64;

/// The second numbers of a compilation's constants.
#[derive(Default)]
pub(in crate::sema) struct Numbers {
    list: Vec<i128>,
    places: HashMap<i128, u32>,
}

impl Numbers {
    pub(in crate::sema) fn add(&mut self, n: i128) -> Written {
        let next = self.list.len() as u32;
        let place = *self.places.entry(n).or_insert(next);

        if place == next {
            self.list.push(n);
        }

        Written(place)
    }

    pub(in crate::sema) fn get(&self, written: Written) -> i128 {
        self.list[written.0 as usize]
    }
}

/// `v`, a constant of type `ty`, as arithmetic in its type reads it.
pub(in crate::sema) fn read_as(ty: TypeId, v: i128) -> i128 {
    if ty == TypeId::S64 && v > i128::from(i64::MAX) && v < BITS {
        v - BITS
    } else {
        v
    }
}

/// The two readings of an operand of a fold, the signed one first.
fn readings(numbers: &Numbers, ty: TypeId, value: i128, origin: Origin) -> (i128, i128) {
    let written = match origin {
        Origin::Unsigned(w) => numbers.get(w),
        _ => value,
    };

    (read_as(ty, value), written)
}

/// The two operands of a fold in type `ty` as its arithmetic reads them, and, where two untyped
/// `s64` numbers have a second reading, those numbers.
pub(super) fn operands(
    numbers: &Numbers,
    unsigned: bool,
    (lt, lv, lo): (TypeId, &Value, Origin),
    (rt, rv, ro): (TypeId, &Value, Origin),
) -> (Value, Value, Option<(i128, i128)>) {
    match (lv, rv) {
        (Value::Int(a), Value::Int(b)) => {
            let (signed_a, unsigned_a) = readings(numbers, lt, *a, lo);
            let (signed_b, unsigned_b) = readings(numbers, rt, *b, ro);

            if unsigned {
                return (Value::Int(unsigned_a), Value::Int(unsigned_b), None);
            }

            let written = ((signed_a, signed_b) != (unsigned_a, unsigned_b))
                .then_some((unsigned_a, unsigned_b));

            (Value::Int(signed_a), Value::Int(signed_b), written)
        }
        // A float takes the number the constant's type says.
        (Value::Int(a), _) => (Value::Int(read_as(lt, *a)), rv.clone(), None),
        (_, Value::Int(b)) => (lv.clone(), Value::Int(read_as(rt, *b)), None),
        _ => (lv.clone(), rv.clone(), None),
    }
}

/// The value of an untyped `s64` constant computed both ways, and its second number where that
/// is another one.
pub(in crate::sema) fn untyped_result(signed: i128, unsigned: i128) -> (i128, Option<i128>) {
    let kept = if signed < 0 && signed >= i128::from(i64::MIN) {
        signed + BITS
    } else {
        signed
    };

    (kept, (kept != unsigned).then_some(unsigned))
}

impl TypeState {
    /// Whether `ty` takes a constant as the number written: an unsigned integer type, or one wider
    /// than 64 bits.
    pub(in crate::sema) fn takes_unsigned(&self, ty: TypeId) -> bool {
        let ty = self.types.repr(ty);

        self.types.wide_int(ty).is_some()
            || matches!(self.types.int_info(ty), Some((bits, signed)) if !signed || bits > 64)
    }

    /// Makes the constant `op` the number a value of type `to` takes.
    pub(in crate::sema) fn read_for(&self, op: &mut Operand, to: TypeId) {
        if let Operand::Const {
            value,
            origin: origin @ Origin::Unsigned(_),
            ..
        } = op
            && let Origin::Unsigned(written) = *origin
            && self.takes_unsigned(to)
        {
            *value = Value::Int(self.written.get(written));
            *origin = Origin::Named;
        }
    }

    /// The constant `op` as a value of type `to` takes it.
    pub(in crate::sema) fn seen_by(&self, mut op: Operand, to: TypeId) -> Operand {
        self.read_for(&mut op, to);
        op
    }
}
