//! The vector operations of `ir::LaneSpec`, run on a vector's bytes in one step.
use super::trap::null_access;
use super::{Interp, Res};
use crate::ir::{LaneKind, LaneOp, LaneSpec};
use crate::layout::DataLayout;

/// The most bytes in a vector.
const MAX_BYTES: usize = 64;

/// The second operand of an operation.
pub(super) enum Rhs<'a> {
    None,
    Vector(&'a [u8]),
    /// The scalar's bits, in its low bytes.
    Scalar(u64),
}

/// One lane's bits: what the lane holds at its size, widened to 64 bits.
type Bits = u64;

/// The lane in `bytes` (1 to 8 of them) in the target's byte order. Bytes are most lanes.
fn load(layout: &DataLayout, bytes: &[u8]) -> Bits {
    match bytes {
        [byte] => Bits::from(*byte),
        _ => layout.read_uint(bytes),
    }
}

/// Store `bits` in the lane `bytes`, in the target's byte order.
fn store(layout: &DataLayout, bytes: &mut [u8], bits: Bits) {
    match bytes {
        [byte] => *byte = bits as u8,
        _ => layout.write_uint(bytes, bits),
    }
}

/// The low `size` bytes of `bits`.
fn narrow(bits: Bits, size: usize) -> Bits {
    if size >= 8 {
        bits
    } else {
        bits & ((1 << (size * 8)) - 1)
    }
}

/// `bits` of a signed lane of `size` bytes, as the `i64` it stands for.
fn signed(bits: Bits, size: usize) -> i64 {
    let spare = 64 - size as u32 * 8;

    ((bits << spare) as i64) >> spare
}

/// All ones, or zero: a lane of a comparison's mask (the store keeps the low bytes).
fn held(held: bool) -> Bits {
    if held {
        u64::MAX
    } else {
        0
    }
}

/// Lane `i` of `out` is `op` on lane `i` of `a` and of the second operand, or on the scalar.
/// Lanes are in the target's byte order.
#[inline(always)]
fn each_lane(
    layout: &DataLayout,
    size: usize,
    (a, rhs, out): (&[u8], &Rhs, &mut [u8]),
    op: impl Fn(Bits, Bits) -> Bits,
) {
    if size == 1 {
        // Byte lanes have no byte order: the common case, as a plain loop.
        for (i, (&x, dst)) in a.iter().zip(out.iter_mut()).enumerate() {
            let x = Bits::from(x);
            let y = match rhs {
                Rhs::Scalar(bits) => narrow(*bits, 1),
                Rhs::Vector(b) => Bits::from(b[i]),
                Rhs::None => x,
            };

            *dst = op(x, y) as u8;
        }

        return;
    }

    let lanes = a.chunks_exact(size).zip(out.chunks_exact_mut(size));

    for (i, (lane, dst)) in lanes.enumerate() {
        let x = load(layout, lane);
        let y = match rhs {
            Rhs::Scalar(bits) => narrow(*bits, size),
            Rhs::Vector(b) => load(layout, &b[i * size..(i + 1) * size]),
            Rhs::None => x,
        };

        store(layout, dst, op(x, y));
    }
}

/// An operation on unsigned or signed integer lanes. `order` compares two lanes as the integers
/// they stand for.
#[inline(always)]
fn int_apply(
    layout: &DataLayout,
    spec: LaneSpec,
    data: (&[u8], &Rhs, &mut [u8]),
    order: impl Fn(Bits, Bits) -> std::cmp::Ordering,
) {
    let size = usize::from(spec.size);
    let pick = |first: bool, x: Bits, y: Bits| {
        if first {
            x
        } else {
            y
        }
    };

    match spec.op {
        LaneOp::Add => each_lane(layout, size, data, u64::wrapping_add),
        LaneOp::Sub => each_lane(layout, size, data, u64::wrapping_sub),
        LaneOp::Mul => each_lane(layout, size, data, u64::wrapping_mul),
        LaneOp::Min => each_lane(layout, size, data, |x, y| pick(order(x, y).is_lt(), x, y)),
        LaneOp::Max => each_lane(layout, size, data, |x, y| pick(order(x, y).is_gt(), x, y)),
        LaneOp::And => each_lane(layout, size, data, |x, y| x & y),
        LaneOp::Or => each_lane(layout, size, data, |x, y| x | y),
        LaneOp::Xor => each_lane(layout, size, data, |x, y| x ^ y),
        LaneOp::Not => each_lane(layout, size, data, |x, _| !x),
        LaneOp::Eq => each_lane(layout, size, data, |x, y| held(order(x, y).is_eq())),
        LaneOp::Ne => each_lane(layout, size, data, |x, y| held(order(x, y).is_ne())),
        LaneOp::Lt => each_lane(layout, size, data, |x, y| held(order(x, y).is_lt())),
        LaneOp::Le => each_lane(layout, size, data, |x, y| held(order(x, y).is_le())),
        LaneOp::Gt => each_lane(layout, size, data, |x, y| held(order(x, y).is_gt())),
        _ => each_lane(layout, size, data, |x, y| held(order(x, y).is_ge())),
    }
}

/// An operation on float lanes of 4 bytes (`f32`) or 8 (`f64`). A comparison with a NaN holds
/// only for `!=`.
#[allow(
    clippy::float_cmp,
    reason = "the vector comparisons are IEEE comparisons of the lanes, exactly"
)]
fn float_apply(layout: &DataLayout, spec: LaneSpec, data: (&[u8], &Rhs, &mut [u8])) {
    macro_rules! each {
        ($t:ty, $bits:ty) => {{
            let size = usize::from(spec.size);
            let float = |bits: Bits| <$t>::from_bits(bits as $bits);
            let first = |held: bool, x: $t, y: $t| {
                if held {
                    x
                } else {
                    y
                }
            };
            let run = |op: &dyn Fn($t, $t) -> Bits| {
                each_lane(layout, size, data, |x, y| op(float(x), float(y)))
            };

            match spec.op {
                LaneOp::Add => run(&|x, y| (x + y).to_bits() as Bits),
                LaneOp::Sub => run(&|x, y| (x - y).to_bits() as Bits),
                LaneOp::Mul => run(&|x, y| (x * y).to_bits() as Bits),
                LaneOp::Min => run(&|x, y| first(x < y, x, y).to_bits() as Bits),
                LaneOp::Max => run(&|x, y| first(x > y, x, y).to_bits() as Bits),
                LaneOp::Eq => run(&|x, y| held(x == y)),
                LaneOp::Ne => run(&|x, y| held(x != y)),
                LaneOp::Lt => run(&|x, y| held(x < y)),
                LaneOp::Le => run(&|x, y| held(x <= y)),
                LaneOp::Gt => run(&|x, y| held(x > y)),
                _ => run(&|x, y| held(x >= y)),
            }
        }};
    }

    if spec.size == 4 {
        each!(f32, u32);
    } else {
        each!(f64, u64);
    }
}

/// Run a lane-wise operation: lane `i` of `out` is `spec`'s operation on lane `i` of `a` and of
/// the second operand, or on the scalar. Lanes are in the target's byte order.
pub(super) fn apply(layout: &DataLayout, spec: LaneSpec, a: &[u8], rhs: &Rhs, out: &mut [u8]) {
    let size = usize::from(spec.size);
    let data = (a, rhs, out);

    match spec.kind {
        _ if spec.op == LaneOp::Splat => each_lane(layout, size, data, |_, y| y),
        LaneKind::Float => float_apply(layout, spec, data),
        LaneKind::Unsigned => int_apply(layout, spec, data, |x, y| x.cmp(&y)),
        LaneKind::Signed => int_apply(layout, spec, data, |x, y| {
            signed(x, size).cmp(&signed(y, size))
        }),
    }
}

/// The integer a mask reduces to, for the operations that give one.
pub(super) fn reduce(layout: &DataLayout, spec: LaneSpec, mask: &[u8]) -> u64 {
    let size = usize::from(spec.size);
    // A mask's lanes are all ones or zero, so what is tested is the same in words of 8 bytes,
    // which are fewer: how `any` and `all` read it. A mask of fewer than 8 bytes goes lane by lane.
    let step = if mask.len() >= 8 {
        8
    } else {
        size
    };
    let words = mask.chunks_exact(step).map(|w| load(layout, w));

    match spec.op {
        LaneOp::ToBits => mask
            .chunks_exact(size)
            .enumerate()
            .fold(0, |bits, (i, lane)| {
                // 16 or more byte lanes pack their top bits, as `pmovmskb` does; wider lanes and
                // shorter vectors their low bits. A mask's lanes are all ones or zero, so the
                // two agree.
                let value = load(layout, lane);
                let bit = if size == 1 && spec.count >= 16 {
                    value >> 7
                } else {
                    value & 1
                };

                bits | bit << i
            }),
        LaneOp::ReduceOr => words.fold(0, |all, w| all | w),
        _ => {
            let all = words.fold(u64::MAX, |all, w| all & w);

            // Words that are not all ones are not a full mask, whatever bits they have.
            if step == 8 && all != u64::MAX {
                0
            } else {
                all
            }
        }
    }
}

impl Interp {
    /// Run the lane operation of `spec` on `args`, the call's operands as `LaneSpec::operands`
    /// counts them: the addresses of the vectors read, the scalar's bits, the address the
    /// result vector is written to. Gives the integer an operation that returns one.
    #[inline(never)]
    pub(super) fn lane_op(&mut self, spec: LaneSpec, args: &[u64]) -> Res<u64> {
        let (vectors, has_scalar, to_memory) = spec.operands();
        let bytes = spec.bytes();
        let mut a = [0u8; MAX_BYTES];
        let mut b = [0u8; MAX_BYTES];
        let mut out = [0u8; MAX_BYTES];

        if vectors > 0 {
            self.read_lanes(args[0], &mut a[..bytes])?;
        }

        if vectors > 1 {
            self.read_lanes(args[1], &mut b[..bytes])?;
        }

        if !to_memory {
            return Ok(reduce(&self.layout, spec, &a[..bytes]));
        }

        let rhs = if has_scalar {
            Rhs::Scalar(args[vectors])
        } else if vectors > 1 {
            Rhs::Vector(&b[..bytes])
        } else {
            Rhs::None
        };

        apply(&self.layout, spec, &a[..bytes], &rhs, &mut out[..bytes]);
        self.write_lanes(args[vectors + usize::from(has_scalar)], &out[..bytes])?;

        Ok(0)
    }

    /// Fill `out` from the vector at `addr`. Like a load, it goes through the program's own
    /// pointer: only an address in the never-mapped first page is refused.
    pub(super) fn read_lanes(&self, addr: u64, out: &mut [u8]) -> Res<()> {
        if addr < 4096 {
            return self.null_trap(null_access("read", addr));
        }

        self.memory().read(self.host_addr(addr), out);

        Ok(())
    }

    /// Store a result vector at `addr`, as a store does.
    fn write_lanes(&mut self, addr: u64, bytes: &[u8]) -> Res<()> {
        if addr < 4096 {
            return self.null_trap(null_access("write", addr));
        }

        self.check_writable(addr, bytes.len())?;
        self.memory().write(self.host_addr(addr), bytes);

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Endian;

    fn spec(op: LaneOp, kind: LaneKind, size: u8, count: u8, scalar: bool) -> LaneSpec {
        LaneSpec::new(op, kind, size, count, scalar).unwrap()
    }

    fn run(layout: &DataLayout, spec: LaneSpec, a: &[u8], rhs: &Rhs) -> Vec<u8> {
        let mut out = vec![0; spec.bytes()];

        apply(layout, spec, a, rhs, &mut out);
        out
    }

    #[test]
    fn integer_lanes_wrap_and_compare_by_their_sign() {
        let layout = DataLayout::host();
        let add = spec(LaneOp::Add, LaneKind::Unsigned, 1, 4, false);

        assert_eq!(
            run(
                &layout,
                add,
                &[250, 1, 2, 255],
                &Rhs::Vector(&[10, 1, 2, 1])
            ),
            [4, 2, 4, 0]
        );

        // 0xFF is 255 as an unsigned lane and -1 as a signed one.
        let lt_unsigned = spec(LaneOp::Lt, LaneKind::Unsigned, 1, 2, true);
        let lt_signed = spec(LaneOp::Lt, LaneKind::Signed, 1, 2, true);

        assert_eq!(
            run(&layout, lt_unsigned, &[0xFF, 1], &Rhs::Scalar(2)),
            [0, 0xFF]
        );
        assert_eq!(
            run(&layout, lt_signed, &[0xFF, 1], &Rhs::Scalar(2)),
            [0xFF, 0xFF]
        );
    }

    #[test]
    fn lanes_follow_the_targets_byte_order() {
        let mut layout = DataLayout::host();

        layout.endian = Endian::Big;

        let add = spec(LaneOp::Add, LaneKind::Unsigned, 2, 2, true);

        // Big-endian 0x00FF and 0x0100, each plus 1.
        assert_eq!(
            run(&layout, add, &[0, 0xFF, 1, 0], &Rhs::Scalar(1)),
            [1, 0, 1, 1]
        );

        let bits = spec(LaneOp::ToBits, LaneKind::Unsigned, 2, 4, false);

        assert_eq!(
            reduce(&layout, bits, &[0xFF, 0xFF, 0, 0, 0, 0, 0xFF, 0xFF]),
            0b1001
        );
    }

    #[test]
    fn float_comparisons_with_nan_are_false_except_not_equal() {
        let layout = DataLayout::host();
        let lanes = [f32::NAN.to_bits(), 1.0f32.to_bits()];
        let mut bytes = [0u8; 8];

        layout.write_uint(&mut bytes[..4], u64::from(lanes[0]));
        layout.write_uint(&mut bytes[4..], u64::from(lanes[1]));

        for (op, expect) in [
            (LaneOp::Eq, [0, u32::MAX]),
            (LaneOp::Ne, [u32::MAX, 0]),
            (LaneOp::Lt, [0, 0]),
            (LaneOp::Ge, [0, u32::MAX]),
        ] {
            let compare = spec(op, LaneKind::Float, 4, 2, true);
            let out = run(
                &layout,
                compare,
                &bytes,
                &Rhs::Scalar(u64::from(1.0f32.to_bits())),
            );
            let masks: Vec<u32> = out.chunks(4).map(|m| layout.read_uint(m) as u32).collect();

            assert_eq!(masks, expect, "{op:?}");
        }
    }

    #[test]
    fn a_splat_fills_every_lane_and_masks_reduce_to_bits() {
        let layout = DataLayout::host();
        let splat = spec(LaneOp::Splat, LaneKind::Unsigned, 2, 4, false);
        let filled = run(&layout, splat, &[0; 8], &Rhs::Scalar(0x0102));

        assert!(
            filled
                .chunks(2)
                .all(|lane| layout.read_uint(lane) == 0x0102)
        );

        let bits = spec(LaneOp::ToBits, LaneKind::Unsigned, 1, 16, false);
        let mut mask = [0u8; 16];

        mask[0] = 0xFF;
        mask[9] = 0xFF;
        assert_eq!(reduce(&layout, bits, &mask), 1 | 1 << 9);

        let any = spec(LaneOp::ReduceOr, LaneKind::Unsigned, 4, 4, false);
        let all = spec(LaneOp::ReduceAnd, LaneKind::Unsigned, 4, 4, false);
        let mut wide = [0xFFu8; 16];

        assert_eq!(reduce(&layout, all, &wide), u64::MAX);
        wide[5] = 0;
        assert_eq!(reduce(&layout, all, &wide), 0);
        assert_ne!(reduce(&layout, any, &wide), 0);
        assert_eq!(reduce(&layout, any, &[0; 16]), 0);
    }

    #[test]
    fn a_spec_names_only_lanes_the_operations_know() {
        assert!(LaneSpec::new(LaneOp::And, LaneKind::Float, 4, 4, false).is_none());
        assert!(LaneSpec::new(LaneOp::Min, LaneKind::Unsigned, 1, 16, true).is_none());
        assert!(LaneSpec::new(LaneOp::Add, LaneKind::Unsigned, 8, 16, false).is_none());
        assert!(LaneSpec::new(LaneOp::Add, LaneKind::Unsigned, 4, 3, false).is_none());
    }
}
