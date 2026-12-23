//! Vector instructions: the dispatch, moves and integer lanes.
use super::super::sem::{B2, Lane, Shift, Ty, U1, VOp};
use super::{Bytes, Fault, Operand, Run, W, lane, low, set_lane, signed};

/// The bytes of one element, which a write mask counts in.
pub(super) fn element(ty: Ty) -> usize {
    usize::try_from(ty.numeric_size()).unwrap_or(8)
}

/// The element size of an instruction that moves or combines whole bits: the name says it for
/// the narrow moves, `W` for the rest.
pub(super) fn bit_element(run: &Run) -> usize {
    let name = run.insn.instruction.name.as_str();

    if name.ends_with("dqu8") || name.ends_with("castb") {
        1
    } else if name.ends_with("dqu16") || name.ends_with("castw") {
        2
    } else if run.enc().w == W::W1 {
        8
    } else {
        4
    }
}

/// Combines the elements of the two sources.
pub(super) fn zip(run: &mut Run, size: usize, f: impl Fn(u64, u64) -> u64) -> Result<(), Fault> {
    let (a, b) = run.sources()?;
    let mut out = [0; 64];

    for i in 0..run.width(0) / size {
        set_lane(&mut out, size, i, f(lane(&a, size, i), lane(&b, size, i)));
    }

    run.write_lanes(0, out, size)
}

/// Maps the elements of operand `source`.
pub(super) fn map(
    run: &mut Run,
    source: usize,
    size: usize,
    f: impl Fn(u64) -> u64,
) -> Result<(), Fault> {
    let a = run.read(source)?;
    let mut out = [0; 64];

    for i in 0..run.width(0) / size {
        set_lane(&mut out, size, i, f(lane(&a, size, i)));
    }

    run.write_lanes(0, out, size)
}

/// Writes a mask result, cleared where the write mask is.
pub(super) fn write_mask(run: &mut Run, bits: u64) -> Result<(), Fault> {
    let selected = run.lane_mask();
    run.set(0, bits & selected)
}

fn compare(run: &mut Run, kind: Lane, size: usize) -> Result<(), Fault> {
    let holds = |a: u64, b: u64| match kind {
        Lane::CmpEq => a == b,
        _ => signed(a, size) > signed(b, size),
    };

    if matches!(run.shape[0], super::Arg::Reg(super::super::Class::Mask, _)) {
        let (a, b) = (run.read(1)?, run.read(2)?);
        let mut bits = 0;

        for i in 0..run.width(1) / size {
            bits |= u64::from(holds(lane(&a, size, i), lane(&b, size, i))) << i;
        }

        return write_mask(run, bits);
    }

    zip(run, size, |a, b| {
        if holds(a, b) {
            low(size)
        } else {
            0
        }
    })
}

fn integer_lanes(run: &mut Run, kind: Lane, size: usize) -> Result<(), Fault> {
    let less = |a, b| signed(a, size) < signed(b, size);

    match kind {
        Lane::CmpEq | Lane::CmpGt => compare(run, kind, size),
        Lane::And | Lane::Or | Lane::Xor | Lane::AndNot => {
            let size = bit_element(run);

            zip(run, size, |a, b| match kind {
                Lane::And => a & b,
                Lane::Or => a | b,
                Lane::Xor => a ^ b,
                _ => !a & b,
            })
        }
        _ => zip(run, size, |a, b| match kind {
            Lane::Add => a.wrapping_add(b),
            Lane::Sub => a.wrapping_sub(b),
            Lane::Mul => a.wrapping_mul(b),
            Lane::MinS => {
                if less(a, b) {
                    a
                } else {
                    b
                }
            }
            Lane::MaxS => {
                if less(a, b) {
                    b
                } else {
                    a
                }
            }
            Lane::MinU => a.min(b),
            _ => a.max(b),
        }),
    }
}

fn saturate_signed(value: i64, size: usize) -> u64 {
    let limit = 1i64 << (size * 8 - 1);
    value.clamp(-limit, limit - 1).cast_unsigned() & low(size)
}

fn saturate_unsigned(value: i64, size: usize) -> u64 {
    value.clamp(0, low(size).cast_signed()).cast_unsigned()
}

fn binary(run: &mut Run, op: B2, size: usize) -> Result<(), Fault> {
    let bits = u64::try_from(size * 8).unwrap_or(64);
    let rotate = move |a: u64, n: u64| {
        if n.is_multiple_of(bits) {
            a
        } else {
            (a << (n % bits) | a >> (bits - n % bits)) & low(size)
        }
    };

    zip(run, size, move |a, b| {
        let (x, y) = (signed(a, size), signed(b, size));
        let (u, v) = (a.cast_signed(), b.cast_signed());

        match op {
            B2::AddSatS => saturate_signed(x + y, size),
            B2::AddSatU => saturate_unsigned(u + v, size),
            B2::SubSatS => saturate_signed(x - y, size),
            B2::SubSatU => saturate_unsigned(u - v, size),
            B2::Avg => (a + b + 1) >> 1,
            B2::MulHiS => ((x * y) >> bits).cast_unsigned() & low(size),
            B2::MulHiU => (a * b) >> bits,
            B2::MulHrs => ((((x * y) >> 14) + 1) >> 1).cast_unsigned() & low(size),
            B2::Sign => match y.cmp(&0) {
                std::cmp::Ordering::Less => a.wrapping_neg() & low(size),
                std::cmp::Ordering::Equal => 0,
                std::cmp::Ordering::Greater => a,
            },
            B2::Shlv => {
                if b < bits {
                    a << b & low(size)
                } else {
                    0
                }
            }
            B2::Shrv => {
                if b < bits {
                    a >> b
                } else {
                    0
                }
            }
            B2::Sarv => (x >> b.min(bits - 1)).cast_unsigned() & low(size),
            B2::Rolv => rotate(a, b),
            B2::Rorv => rotate(a, bits - b % bits),
        }
    })
}

fn shift(run: &mut Run, kind: Shift, size: usize) -> Result<(), Fault> {
    let bits = u64::try_from(size * 8).unwrap_or(64);
    let immediate = run.enc().imm == 1;
    let (source, count) = if immediate {
        // The legacy form shifts in place.
        (usize::from(run.places() == 2), run.imm() & 0xff)
    } else {
        let source = usize::from(run.places() == 3);
        let count = run.read(source + 1)?;

        (source, lane(&count, 8, 0))
    };

    map(run, source, size, |a| match kind {
        Shift::Left if count < bits => a << count & low(size),
        Shift::Logical if count < bits => a >> count,
        Shift::Arith => (signed(a, size) >> count.min(bits - 1)).cast_unsigned() & low(size),
        Shift::Left | Shift::Logical => 0,
    })
}

fn unary(run: &mut Run, op: U1, ty: Ty, scalar: bool) -> Result<(), Fault> {
    let size = element(ty);
    let bits = u32::try_from(size * 8).unwrap_or(64);

    match op {
        U1::Popcnt => map(run, 1, size, |a| u64::from(a.count_ones())),
        U1::Lzcnt => map(run, 1, size, |a| u64::from(a.leading_zeros() - (64 - bits))),
        U1::Conflict => {
            let a = run.read(1)?;
            let mut out = [0; 64];

            for i in 0..run.width(0) / size {
                let mine = lane(&a, size, i);
                let earlier = (0..i).fold(0u64, |acc, j| {
                    acc | u64::from(lane(&a, size, j) == mine) << j
                });

                set_lane(&mut out, size, i, earlier);
            }

            run.write_lanes(0, out, size)
        }
        U1::Rcp | U1::Rsqrt => super::numeric::reciprocal(run, op == U1::Rsqrt, ty, scalar),
    }
}

fn zero_upper(run: &mut Run) {
    let all = run.insn.instruction.name.ends_with("zeroall");

    for register in &mut run.state.vector[..16] {
        let from = if all {
            0
        } else {
            16
        };

        register[from..].fill(0);
    }
}

fn mov_scalar(run: &mut Run, bytes: usize) -> Result<(), Fault> {
    let selected = run.lane_mask() & 1 != 0;
    let mut out: Bytes = [0; 64];

    if selected {
        let source = run.read(1)?;

        out[..bytes].copy_from_slice(&source[..bytes]);
    } else if matches!(run.operand(0), Operand::Mem(_)) {
        // A masked-off store does not touch memory.
        return Ok(());
    } else if !run.insn.mask.is_some_and(|(_, zero)| zero) {
        let kept = run.read(0)?;

        out[..bytes].copy_from_slice(&kept[..bytes]);
    }

    run.write(0, &out)
}

pub(super) fn run(run: &mut Run, op: VOp) -> Result<(), Fault> {
    use VOp as V;

    match op {
        V::Move => {
            let value = run.read(1)?;
            let size = bit_element(run);

            move_lanes(run, value, size)
        }
        V::MovScalarInt(n) => mov_scalar(run, usize::try_from(n).unwrap_or(8)),
        V::MovScalarFloat(ty) => mov_scalar(run, element(ty)),
        V::Broadcast(n) => super::shuffle::broadcast(run, usize::try_from(n).unwrap_or(64)),
        V::Lanes(kind, ty, scalar) => match kind {
            Lane::FAdd | Lane::FSub | Lane::FMul | Lane::FDiv | Lane::FMin | Lane::FMax => {
                super::numeric::lanes(run, kind, ty, scalar)
            }
            _ => integer_lanes(run, kind, element(ty)),
        },
        V::Sqrt(ty, scalar) => super::numeric::sqrt(run, ty, scalar),
        V::Abs(ty) => {
            let size = element(ty);

            map(run, 1, size, |a| {
                signed(a, size).wrapping_abs().cast_unsigned() & low(size)
            })
        }
        V::Shift(kind, ty) => shift(run, kind, element(ty)),
        V::Bin(b, ty) => binary(run, b, element(ty)),
        V::RotImm(left, ty) => {
            let size = element(ty);
            let bits = u64::try_from(size * 8).unwrap_or(64);
            let by = run.imm() % bits;
            let by = if left {
                by
            } else {
                (bits - by) % bits
            };

            map(run, 1, size, |a| {
                if by == 0 {
                    a
                } else {
                    (a << by | a >> (bits - by)) & low(size)
                }
            })
        }
        V::Unary(u, ty, scalar) => unary(run, u, ty, scalar),
        V::Nop => {
            if run.insn.instruction.name != "emms" {
                zero_upper(run);
            }

            Ok(())
        }
        V::CvtDq(cvt) => super::numeric::convert_dwords(run, cvt),
        V::Cvt(conv) => super::numeric::convert(run, conv),
        V::Round(ty, scalar) => super::numeric::round(run, ty, scalar),
        V::Fma(kind, order, ty, scalar) => super::numeric::fused(run, kind, order, ty, scalar),
        V::Comis(ty) => super::numeric::compare_flags(run, ty),
        V::FCmp(ty, scalar) => super::numeric::compare(run, ty, scalar),
        V::Half(to_half) => super::numeric::half(run, to_half),
        V::Dp(ty) => super::numeric::dot(run, ty),
        V::AddSub(ty) => super::numeric::add_sub(run, ty),
        V::Horizontal(subtract, saturate, ty) => {
            super::shuffle::horizontal(run, subtract, saturate, ty)
        }
        V::Gather(index, size) => super::memory::gather(run, index, size),
        V::Scatter(index, size) => super::memory::scatter(run, index, size),
        V::MaskMov(ty) => super::memory::mask_move(run, element(ty)),
        V::Compress(ty) => super::memory::compress(run, element(ty)),
        V::Expand(ty) => super::memory::expand(run, element(ty)),
        V::Aes(aes) => super::crypto::aes(run, aes),
        V::Sha(sha) => super::crypto::sha(run, sha),
        V::Gf(gf) => super::crypto::galois(run, gf),
        V::Pclmul(_) => super::crypto::carryless(run),
        V::Pcmpstr(explicit, mask) => super::crypto::string_compare(run, explicit, mask),
        _ => super::shuffle::run(run, op),
    }
}

/// `dst, src` of a move, through the write mask.
fn move_lanes(run: &mut Run, value: Bytes, size: usize) -> Result<(), Fault> {
    // A masked store leaves the other elements of memory alone.
    if let (Some(_), Operand::Mem(_)) = (run.insn.mask, run.operand(0)) {
        let address = run.address_of(0);
        let selected = run.lane_mask();

        for i in 0..run.width(0) / size {
            if selected >> i & 1 != 0 {
                let at = address.wrapping_add(u64::try_from(i * size).unwrap_or(0));

                run.store(at, &value[i * size..(i + 1) * size])?;
            }
        }

        return Ok(());
    }

    run.write_lanes(0, value, size)
}
