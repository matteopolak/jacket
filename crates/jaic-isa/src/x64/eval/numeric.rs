//! Floating-point lanes, conversions, fused multiply-add and compares.
#![expect(
    clippy::float_cmp,
    reason = "the processor compares exactly, and unordered operands are cases of their own"
)]
use super::super::sem::{Conv, Cvt, FmaKind, Lane, Ty};
use super::float::{self, Arithmetic};
use super::vector::{element, map, write_mask, zip};
use super::{Arg, Bytes, Class, Fault, Flags, Operand, Run, lane, low, set_lane, signed};

/// Arithmetic is computed rounding to nearest with subnormals kept, as `MXCSR` starts.
fn default_rounding(run: &Run) -> Result<(), Fault> {
    if run.state.mxcsr & 0xe040 == 0 {
        Ok(())
    } else {
        Err(Fault::Unsupported(
            "floating-point arithmetic with a changed `MXCSR` rounding or flush mode",
        ))
    }
}

/// The rounding mode `MXCSR` holds.
fn current_rounding(run: &Run) -> u32 {
    run.state.mxcsr >> 13 & 3
}

/// A scalar operation: lane 0 of the two sources, the rest from the first.
fn low_lane(run: &mut Run, size: usize, f: impl Fn(u64, u64) -> u64) -> Result<(), Fault> {
    let (a, b) = run.sources()?;
    let selected = run.lane_mask() & 1 != 0;
    let mut out = a;
    let value = if selected {
        f(lane(&a, size, 0), lane(&b, size, 0))
    } else if run.insn.mask.is_some_and(|(_, zero)| zero) {
        0
    } else {
        lane(&run.read(0)?, size, 0)
    };

    set_lane(&mut out, size, 0, value);
    run.write(0, &out)
}

fn per_lane(run: &mut Run, ty: Ty, scalar: bool, f: impl Fn(u64, u64) -> u64) -> Result<(), Fault> {
    if scalar {
        low_lane(run, element(ty), f)
    } else {
        zip(run, element(ty), f)
    }
}

pub(super) fn lanes(run: &mut Run, kind: Lane, ty: Ty, scalar: bool) -> Result<(), Fault> {
    default_rounding(run)?;
    per_lane(run, ty, scalar, |a, b| match kind {
        Lane::FAdd => float::arithmetic(ty, Arithmetic::Add, a, b),
        Lane::FSub => float::arithmetic(ty, Arithmetic::Sub, a, b),
        Lane::FMul => float::arithmetic(ty, Arithmetic::Mul, a, b),
        Lane::FDiv => float::arithmetic(ty, Arithmetic::Div, a, b),
        Lane::FMin => float::extreme(ty, true, a, b),
        _ => float::extreme(ty, false, a, b),
    })
}

pub(super) fn sqrt(run: &mut Run, ty: Ty, scalar: bool) -> Result<(), Fault> {
    default_rounding(run)?;

    if scalar {
        low_lane(run, element(ty), |_, b| float::square_root(ty, b))
    } else {
        map(run, 1, element(ty), |a| float::square_root(ty, a))
    }
}

pub(super) fn reciprocal(run: &mut Run, root: bool, ty: Ty, scalar: bool) -> Result<(), Fault> {
    // `rcpps` and `rsqrtps` take subnormals for zero and give none; `rcp14` handles them.
    let flush = !run.insn.instruction.name.contains("14");
    let f = |a| {
        if flush {
            float::flush(ty, float::reciprocal(ty, root, float::flush(ty, a)))
        } else {
            float::reciprocal(ty, root, a)
        }
    };

    if scalar {
        low_lane(run, element(ty), |_, b| f(b))
    } else {
        map(run, 1, element(ty), f)
    }
}

pub(super) fn add_sub(run: &mut Run, ty: Ty) -> Result<(), Fault> {
    default_rounding(run)?;
    let size = element(ty);
    let (a, b) = run.sources()?;
    let mut out = [0; 64];

    for i in 0..run.width(0) / size {
        let op = if i % 2 == 0 {
            Arithmetic::Sub
        } else {
            Arithmetic::Add
        };

        set_lane(
            &mut out,
            size,
            i,
            float::arithmetic(ty, op, lane(&a, size, i), lane(&b, size, i)),
        );
    }

    run.write(0, &out)
}

/// `dpps` and `dppd`: the immediate's high bits pick the products, its low bits where their
/// sum goes. Where several `NaN`s meet, a processor may keep another one's payload.
pub(super) fn dot(run: &mut Run, ty: Ty) -> Result<(), Fault> {
    default_rounding(run)?;
    let size = element(ty);
    let count = 16 / size;
    let imm = run.imm();
    let (a, b) = run.sources()?;
    let mut out = [0; 64];

    for base in (0..run.width(0) / size).step_by(count) {
        let products: Vec<u64> = (0..count)
            .map(|i| {
                if imm >> (4 + i) & 1 != 0 {
                    float::arithmetic(
                        ty,
                        Arithmetic::Mul,
                        lane(&a, size, base + i),
                        lane(&b, size, base + i),
                    )
                } else {
                    0
                }
            })
            .collect();
        let sum = if count == 4 {
            let add = |x, y| float::arithmetic(ty, Arithmetic::Add, x, y);
            add(add(products[0], products[1]), add(products[2], products[3]))
        } else {
            float::arithmetic(ty, Arithmetic::Add, products[0], products[1])
        };

        for i in 0..count {
            if imm >> i & 1 != 0 {
                set_lane(&mut out, size, base + i, sum);
            }
        }
    }

    run.write(0, &out)
}

pub(super) fn fused(
    run: &mut Run,
    kind: FmaKind,
    order: u16,
    ty: Ty,
    scalar: bool,
) -> Result<(), Fault> {
    default_rounding(run)?;
    let size = element(ty);
    let (d, s2, s3) = (run.read(0)?, run.read(1)?, run.read(2)?);
    let mut out = d;
    let count = if scalar {
        1
    } else {
        run.width(0) / size
    };

    for i in 0..count {
        let [x, y, z] = [&d, &s2, &s3].map(|v| lane(v, size, i));
        let (a, b, c) = match order {
            132 => (x, z, y),
            213 => (y, x, z),
            _ => (y, z, x),
        };
        let negate = matches!(kind, FmaKind::Nmadd | FmaKind::Nmsub);
        let subtract = match kind {
            FmaKind::Madd | FmaKind::Nmadd => false,
            FmaKind::Msub | FmaKind::Nmsub => true,
            FmaKind::MaddSub => i % 2 == 0,
            FmaKind::MsubAdd => i % 2 == 1,
        };

        set_lane(
            &mut out,
            size,
            i,
            float::fused(ty, a, b, c, negate, subtract),
        );
    }

    if scalar {
        if run.lane_mask() & 1 == 0 {
            let zero = run.insn.mask.is_some_and(|(_, zero)| zero);
            let kept = if zero {
                0
            } else {
                lane(&d, size, 0)
            };

            set_lane(&mut out, size, 0, kept);
        }

        return run.write(0, &out);
    }

    run.write_lanes(0, out, size)
}

/// `comiss` and its family: `ZF`, `PF` and `CF` from comparing the low lanes.
pub(super) fn compare_flags(run: &mut Run, ty: Ty) -> Result<(), Fault> {
    let size = element(ty);
    let a = float::value(ty, lane(&run.read(0)?, size, 0));
    let b = float::value(ty, lane(&run.read(1)?, size, 0));
    let unordered = a.is_nan() || b.is_nan();

    run.state.flags.0 &= !Flags::STATUS;
    run.state.flags.set(Flags::ZF, unordered || a == b);
    run.state.flags.set(Flags::PF, unordered);
    run.state.flags.set(Flags::CF, unordered || a < b);
    Ok(())
}

pub(super) fn compare(run: &mut Run, ty: Ty, scalar: bool) -> Result<(), Fault> {
    let size = element(ty);
    let predicate = run.imm()
        & if run.places() == 2 {
            7
        } else {
            31
        };

    if matches!(run.shape[0], Arg::Reg(Class::Mask, _)) {
        let (a, b) = (run.read(1)?, run.read(2)?);
        let count = if scalar {
            1
        } else {
            run.width(1) / size
        };
        let bits = (0..count).fold(0, |bits, i| {
            let holds = float::compares(ty, predicate, lane(&a, size, i), lane(&b, size, i));
            bits | u64::from(holds) << i
        });

        return write_mask(run, bits);
    }

    per_lane(run, ty, scalar, |a, b| {
        if float::compares(ty, predicate, a, b) {
            low(size)
        } else {
            0
        }
    })
}

pub(super) fn round(run: &mut Run, ty: Ty, scalar: bool) -> Result<(), Fault> {
    let imm = run.imm();
    let mode = if imm & 4 != 0 {
        current_rounding(run)
    } else {
        u32::try_from(imm & 3).unwrap_or(0)
    };
    // Only `rndscale`, the `EVEX` one, reads the scale.
    let scale = if run.enc().space == super::Space::Evex {
        u32::try_from(imm >> 4 & 15).unwrap_or(0)
    } else {
        0
    };
    let f = |x| float::round_lane(ty, x, mode, scale);

    if scalar {
        low_lane(run, element(ty), |_, b| f(b))
    } else {
        map(run, 1, element(ty), f)
    }
}

/// Converts `count` elements of operand `source` from `from`-byte to `to`-byte ones.
fn resize(
    run: &mut Run,
    source: usize,
    from: usize,
    to: usize,
    f: impl Fn(u64) -> u64,
) -> Result<(), Fault> {
    let a = run.read(source)?;
    let count = (run.width(source) / from).min(run.width(0) / to);
    let mut out: Bytes = [0; 64];

    for i in 0..count {
        set_lane(&mut out, to, i, f(lane(&a, from, i)));
    }

    run.write_lanes(0, out, to)?;

    // A conversion to fewer bytes than an `xmm` register clears the rest of it.
    if let Operand::Vec(r) = run.operand(0)
        && run.insn.length != 8
    {
        let width = run.width(0);

        if width < 16 {
            run.state.vector[usize::from(r)][width..16].fill(0);
        }
    }

    Ok(())
}

pub(super) fn convert_dwords(run: &mut Run, cvt: Cvt) -> Result<(), Fault> {
    let mode = current_rounding(run);

    match cvt {
        Cvt::IntToFloat => {
            default_rounding(run)?;
            resize(run, 1, 4, 4, |a| {
                float::from_integer(Ty::F32, i128::from(signed(a, 4)))
            })
        }
        Cvt::FloatToInt => resize(run, 1, 4, 4, |a| {
            float::to_integer(float::value(Ty::F32, a), mode, 4, false)
        }),
        Cvt::FloatToIntTrunc => resize(run, 1, 4, 4, |a| {
            float::to_integer(float::value(Ty::F32, a), 3, 4, false)
        }),
    }
}

pub(super) fn convert(run: &mut Run, conv: Conv) -> Result<(), Fault> {
    let mode = current_rounding(run);
    let integer = |value: u64, bytes: usize, unsigned: bool| {
        if unsigned {
            i128::from(value)
        } else {
            i128::from(signed(value, bytes))
        }
    };

    match conv {
        Conv::IntToFloat(from, to, unsigned) => {
            default_rounding(run)?;
            let (from, to_bytes) = (element(from), element(to));

            resize(run, 1, from, to_bytes, |a| {
                float::from_integer(to, integer(a, from, unsigned))
            })
        }
        Conv::FloatToInt(from, to, truncate, unsigned) => {
            let mode = if truncate {
                3
            } else {
                mode
            };
            let to = element(to);

            resize(run, 1, element(from), to, |a| {
                float::to_integer(float::value(from, a), mode, to, unsigned)
            })
        }
        Conv::FloatToFloat(from, to) => {
            default_rounding(run)?;
            resize(run, 1, element(from), element(to), |a| {
                float::convert(from, a)
            })
        }
        Conv::ScalarFloat(from, to) => {
            default_rounding(run)?;
            let (into, from_bytes) = (element(to), element(from));
            let selected = run.lane_mask() & 1 != 0;
            let zero = run.insn.mask.is_some_and(|(_, zero)| zero);
            let (a, b) = run.sources()?;
            let mut out = a;
            let value = if selected {
                float::convert(from, lane(&b, from_bytes, 0))
            } else if zero {
                0
            } else {
                lane(&run.read(0)?, into, 0)
            };

            set_lane(&mut out, into, 0, value);
            run.write(0, &out)
        }
        Conv::GprToScalar(to, unsigned) => {
            default_rounding(run)?;
            let (first, last) = if run.places() == 3 {
                (1, 2)
            } else {
                (0, 1)
            };
            let mut out = run.read(first)?;
            let bytes = run.width(last);
            let value = run.value(last)?;

            set_lane(
                &mut out,
                element(to),
                0,
                float::from_integer(to, integer(value, bytes, unsigned)),
            );
            run.write(0, &out)
        }
        Conv::ScalarToGpr(from, truncate, unsigned) => {
            let mode = if truncate {
                3
            } else {
                mode
            };
            let a = lane(&run.read(1)?, element(from), 0);
            let bytes = run.width(0);

            run.set(
                0,
                float::to_integer(float::value(from, a), mode, bytes, unsigned),
            )
        }
    }
}

/// `cvtph2ps` and `cvtps2ph`.
pub(super) fn half(run: &mut Run, to_half: bool) -> Result<(), Fault> {
    if !to_half {
        return resize(run, 1, 2, 4, float::half_to_single);
    }

    let imm = run.imm();
    let mode = if imm & 4 != 0 {
        current_rounding(run)
    } else {
        u32::try_from(imm & 3).unwrap_or(0)
    };

    // A masked store to memory leaves the other elements alone.
    if let (Some(_), Operand::Mem(_)) = (run.insn.mask, run.operand(0)) {
        let a = run.read(1)?;
        let address = run.address_of(0);
        let selected = run.lane_mask();

        for i in 0..run.width(0) / 2 {
            if selected >> i & 1 != 0 {
                let value = float::single_to_half(lane(&a, 4, i), mode);
                let at = address.wrapping_add(u64::try_from(i * 2).unwrap_or(0));

                run.store(at, &value.to_le_bytes()[..2])?;
            }
        }

        return Ok(());
    }

    resize(run, 1, 4, 2, |a| float::single_to_half(a, mode))
}
