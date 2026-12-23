//! Instructions that rearrange elements, and the multiply-and-sum ones.
use super::super::sem::{DupKind, Sat, Ty, VOp};
use super::vector::{bit_element, element, write_mask, zip};
use super::{Fault, Flags, Operand, Run, lane, low, set_lane, signed};

pub(super) fn broadcast(run: &mut Run, chunk: usize) -> Result<(), Fault> {
    let source = run.read(1)?;
    let mut out = [0; 64];

    for at in (0..run.width(0)).step_by(chunk) {
        out[at..at + chunk].copy_from_slice(&source[..chunk]);
    }

    let size = if chunk < 4 {
        chunk
    } else {
        bit_element(run)
    };
    run.write_lanes(0, out, size)
}

/// The bytes that lane-local shuffles work within: 16, or all of an MMX register.
fn block(run: &Run) -> usize {
    usize::from(run.insn.length).min(16)
}

/// Builds the result element by element.
fn build(run: &mut Run, size: usize, f: impl Fn(usize) -> u64) -> Result<(), Fault> {
    let mut out = [0; 64];

    for i in 0..run.width(0) / size {
        set_lane(&mut out, size, i, f(i));
    }

    run.write_lanes(0, out, size)
}

pub(super) fn horizontal(
    run: &mut Run,
    subtract: bool,
    saturate: bool,
    ty: Ty,
) -> Result<(), Fault> {
    let size = element(ty);
    let half = block(run) / size / 2;
    let (a, b) = run.sources()?;

    build(run, size, |i| {
        let base = i / (half * 2) * (half * 2);
        let within = i - base;
        let (source, pair) = if within < half {
            (&a, base + within * 2)
        } else {
            (&b, base + (within - half) * 2)
        };
        let (x, y) = (lane(source, size, pair), lane(source, size, pair + 1));

        if matches!(ty, Ty::F32 | Ty::F64) {
            let op = if subtract {
                super::float::Arithmetic::Sub
            } else {
                super::float::Arithmetic::Add
            };
            return super::float::arithmetic(ty, op, x, y);
        }

        let (x, y) = (signed(x, size), signed(y, size));
        let mut r = if subtract {
            x - y
        } else {
            x + y
        };

        if saturate {
            r = r.clamp(i64::from(i16::MIN), i64::from(i16::MAX));
        }

        r.cast_unsigned() & low(size)
    })
}

/// Sums of products into wider lanes: `pmaddwd`, `pmaddubsw`, `pdpbusd`, `pdpwssd`.
fn multiply_add(
    run: &mut Run,
    narrow: usize,
    first_unsigned: bool,
    saturate: bool,
    accumulate: bool,
    wide: usize,
) -> Result<(), Fault> {
    let (a, b) = if accumulate {
        (run.read(1)?, run.read(2)?)
    } else {
        run.sources()?
    };
    let sums = if accumulate {
        run.read(0)?
    } else {
        [0; 64]
    };

    build(run, wide, |i| {
        let per = wide / narrow;
        let mut sum = signed(lane(&sums, wide, i), wide);

        for j in i * per..(i + 1) * per {
            let x = if first_unsigned {
                lane(&a, narrow, j).cast_signed()
            } else {
                signed(lane(&a, narrow, j), narrow)
            };

            sum += x * signed(lane(&b, narrow, j), narrow);
        }

        if saturate {
            sum = sum.clamp(i64::from(i16::MIN), i64::from(i16::MAX));
        }

        sum.cast_unsigned() & low(wide)
    })
}

fn sum_differences(run: &mut Run) -> Result<(), Fault> {
    let (a, b) = run.sources()?;

    build(run, 8, |i| {
        (i * 8..i * 8 + 8)
            .map(|j| u64::from(a[j].abs_diff(b[j])))
            .sum()
    })
}

fn multiple_sums(run: &mut Run) -> Result<(), Fault> {
    let imm = run.imm();
    let (a, b) = run.sources()?;

    build(run, 2, |i| {
        let (lane_at, j) = (i / 8, i % 8);
        let control = imm >> (lane_at * 3);
        let from_a = lane_at * 16 + usize::try_from(control >> 2 & 1).unwrap_or(0) * 4;
        let from_b = lane_at * 16 + usize::try_from(control & 3).unwrap_or(0) * 4;

        (0..4)
            .map(|k| u64::from(a[from_a + j + k].abs_diff(b[from_b + k])))
            .sum()
    })
}

fn multiply_52(run: &mut Run, high: bool) -> Result<(), Fault> {
    let (d, a, b) = (run.read(0)?, run.read(1)?, run.read(2)?);

    build(run, 8, |i| {
        let mask = (1u64 << 52) - 1;
        let product = u128::from(lane(&a, 8, i) & mask) * u128::from(lane(&b, 8, i) & mask);
        let shifted = if high {
            product >> 52
        } else {
            product
        };
        let part = u64::try_from(shifted & u128::from(mask)).unwrap_or(0);

        lane(&d, 8, i).wrapping_add(part)
    })
}

fn multiply_even(run: &mut Run, is_signed: bool) -> Result<(), Fault> {
    zip(run, 8, |a, b| {
        if is_signed {
            (signed(a, 4) * signed(b, 4)).cast_unsigned()
        } else {
            (a & low(4)) * (b & low(4))
        }
    })
}

fn minimum_position(run: &mut Run) -> Result<(), Fault> {
    let a = run.read(1)?;
    let (at, value) = (0..8)
        .map(|i| (i, lane(&a, 2, i)))
        .min_by_key(|&(i, v)| (v, i))
        .unwrap_or((0, 0));
    let mut out = [0; 64];

    set_lane(&mut out, 2, 0, value);
    set_lane(&mut out, 2, 1, u64::try_from(at).unwrap_or(0));
    run.write(0, &out)
}

fn unpack(run: &mut Run, high: bool, size: usize) -> Result<(), Fault> {
    let per_block = block(run) / size;
    let (a, b) = run.sources()?;

    build(run, size, |i| {
        let base = i / per_block * per_block;
        let within = i - base;
        let start = base
            + if high {
                per_block / 2
            } else {
                0
            };
        let source = if within.is_multiple_of(2) {
            &a
        } else {
            &b
        };

        lane(source, size, start + within / 2)
    })
}

/// `pack*`: each block takes the narrowed elements of the first source, then of the second.
fn pack(run: &mut Run, from: usize, unsigned: bool) -> Result<(), Fault> {
    let to = from / 2;
    let per_block = block(run) / from;
    let (a, b) = run.sources()?;

    build(run, to, |i| {
        let base = i / (per_block * 2);
        let within = i % (per_block * 2);
        let source = if within < per_block {
            &a
        } else {
            &b
        };
        let value = signed(
            lane(source, from, base * per_block + within % per_block),
            from,
        );
        let limit = 1i64 << (to * 8 - 1);
        let clamped = if unsigned {
            value.clamp(0, limit * 2 - 1)
        } else {
            value.clamp(-limit, limit - 1)
        };

        clamped.cast_unsigned() & low(to)
    })
}

/// `pshufd`, `pshufhw`, `pshuflw` and `permilps`: four elements chosen by two bits each.
fn shuffle_four(run: &mut Run, size: usize, first: usize) -> Result<(), Fault> {
    let imm = run.imm();
    let a = run.read(1)?;
    let per_block = 16 / size;

    build(run, size, |i| {
        let base = i / per_block * per_block;
        let within = i - base;

        if within < first || within >= first + 4 {
            return lane(&a, size, i);
        }

        let pick = imm >> ((within - first) * 2) & 3;
        lane(&a, size, base + first + usize::try_from(pick).unwrap_or(0))
    })
}

fn shuffle_two_sources(run: &mut Run, size: usize) -> Result<(), Fault> {
    let imm = run.imm();
    let (a, b) = run.sources()?;
    let pick = |shift: usize, bits: u64| usize::try_from(imm >> shift & bits).unwrap_or(0);

    build(run, size, |i| {
        if size == 4 {
            let (base, within) = (i / 4 * 4, i % 4);
            let source = if within < 2 {
                &a
            } else {
                &b
            };

            lane(source, 4, base + pick(within * 2, 3))
        } else {
            let (base, within) = (i / 2 * 2, i % 2);
            let source = if within == 0 {
                &a
            } else {
                &b
            };

            lane(source, 8, base + pick(i, 1))
        }
    })
}

/// `palignr` within each block, `valign` across the whole vector: the second source is the
/// low part of the concatenation.
fn align(run: &mut Run, size: usize, per: usize) -> Result<(), Fault> {
    let by = usize::try_from(run.imm() & 0xff).unwrap_or(0);
    let by = if size == 1 {
        by
    } else {
        by % per
    };
    let (a, b) = run.sources()?;

    build(run, size, |i| {
        let base = i / per * per;
        let at = i - base + by;

        if at < per {
            lane(&b, size, base + at)
        } else if at < per * 2 {
            lane(&a, size, base + at - per)
        } else {
            0
        }
    })
}

fn byte_shift(run: &mut Run, left: bool) -> Result<(), Fault> {
    let by = usize::try_from(run.imm() & 0xff).unwrap_or(0).min(16);
    let source = usize::from(run.places() == 2);
    let a = run.read(source)?;

    build(run, 1, |i| {
        let (base, within) = (i / 16 * 16, i % 16);
        let from = if left {
            within.checked_sub(by)
        } else {
            Some(within + by).filter(|&at| at < 16)
        };

        from.map_or(0, |at| u64::from(a[base + at]))
    })
}

fn blend_immediate(run: &mut Run, size: usize) -> Result<(), Fault> {
    let imm = run.imm();
    let (a, b) = run.sources()?;

    build(run, size, |i| {
        // `pblendw` repeats its eight bits in each 128-bit lane.
        let bit = if size == 2 {
            i % 8
        } else {
            i
        };
        let source = if imm >> bit & 1 != 0 {
            &b
        } else {
            &a
        };

        lane(source, size, i)
    })
}

fn blend_variable(run: &mut Run, size: usize) -> Result<(), Fault> {
    // The legacy form's selector is `xmm0`.
    let (a, b, selector) = if run.enc().space == super::Space::Legacy {
        (run.read(0)?, run.read(1)?, run.state.vector[0])
    } else {
        (run.read(1)?, run.read(2)?, run.read(3)?)
    };

    build(run, size, |i| {
        let chosen = selector[i * size + size - 1] & 0x80 != 0;

        lane(
            if chosen {
                &b
            } else {
                &a
            },
            size,
            i,
        )
    })
}

fn blend_mask(run: &mut Run, size: usize) -> Result<(), Fault> {
    let (a, b) = (run.read(1)?, run.read(2)?);
    let selected = run.lane_mask();
    let zero = run.insn.mask.is_some_and(|(_, zero)| zero);
    let mut out = [0; 64];

    for i in 0..run.width(0) / size {
        let value = if selected >> i & 1 != 0 {
            lane(&b, size, i)
        } else if zero {
            0
        } else {
            lane(&a, size, i)
        };

        set_lane(&mut out, size, i, value);
    }

    run.write(0, &out)
}

fn shuffle_bytes(run: &mut Run) -> Result<(), Fault> {
    let within = block(run) - 1;
    let (a, b) = run.sources()?;

    build(run, 1, |i| {
        if b[i] & 0x80 != 0 {
            0
        } else {
            u64::from(a[(i & !within) + (usize::from(b[i]) & within)])
        }
    })
}

fn permute(run: &mut Run, size: usize) -> Result<(), Fault> {
    let count = run.width(0) / size;

    if run.enc().imm == 1 {
        let imm = run.imm();
        let a = run.read(1)?;

        return build(run, size, |i| {
            let pick = usize::try_from(imm >> (i % 4 * 2) & 3).unwrap_or(0);
            lane(&a, size, i / 4 * 4 + pick)
        });
    }

    let (indices, a) = (run.read(1)?, run.read(2)?);

    build(run, size, |i| {
        let pick = usize::try_from(lane(&indices, size, i)).unwrap_or(0) % count;
        lane(&a, size, pick)
    })
}

/// `permt2*` overwrites its first table, `permi2*` its indices.
fn permute_two(run: &mut Run, size: usize, indices_in_destination: bool) -> Result<(), Fault> {
    let (d, s1, s2) = (run.read(0)?, run.read(1)?, run.read(2)?);
    let (indices, first) = if indices_in_destination {
        (d, s1)
    } else {
        (s1, d)
    };
    let count = run.width(0) / size;

    build(run, size, |i| {
        let pick = usize::try_from(lane(&indices, size, i) & 0xff).unwrap_or(0) % (count * 2);
        let table = if pick < count {
            &first
        } else {
            &s2
        };

        lane(table, size, pick % count)
    })
}

fn permute_within(run: &mut Run, size: usize) -> Result<(), Fault> {
    if run.enc().imm == 1 {
        if size == 4 {
            return shuffle_four(run, 4, 0);
        }

        let imm = run.imm();
        let a = run.read(1)?;

        return build(run, 8, |i| {
            let pick = usize::try_from(imm >> i & 1).unwrap_or(0);
            lane(&a, 8, i / 2 * 2 + pick)
        });
    }

    let (a, control) = (run.read(1)?, run.read(2)?);
    let per = 16 / size;

    build(run, size, |i| {
        let c = lane(&control, size, i);
        // A double's selector is bit 1 of its control.
        let pick = if size == 4 {
            c & 3
        } else {
            c >> 1 & 1
        };

        lane(&a, size, i / per * per + usize::try_from(pick).unwrap_or(0))
    })
}

fn permute_halves(run: &mut Run) -> Result<(), Fault> {
    let imm = run.imm();
    let (a, b) = (run.read(1)?, run.read(2)?);
    let mut out = [0; 64];

    for half in 0..2 {
        let control = imm >> (half * 4);

        if control & 8 == 0 {
            let source = if control & 2 == 0 {
                &a
            } else {
                &b
            };
            let at = usize::try_from(control & 1).unwrap_or(0) * 16;

            out[half * 16..half * 16 + 16].copy_from_slice(&source[at..at + 16]);
        }
    }

    run.write(0, &out)
}

fn shuffle_blocks(run: &mut Run) -> Result<(), Fault> {
    let imm = run.imm();
    let (a, b) = (run.read(1)?, run.read(2)?);
    let blocks = run.width(0) / 16;
    let bits = if blocks == 4 {
        2
    } else {
        1
    };
    let mut out = [0; 64];

    for i in 0..blocks {
        let source = if i < blocks / 2 {
            &a
        } else {
            &b
        };
        let pick = usize::try_from(imm >> (i * bits)).unwrap_or(0) % blocks;

        out[i * 16..i * 16 + 16].copy_from_slice(&source[pick * 16..pick * 16 + 16]);
    }

    let size = bit_element(run);
    run.write_lanes(0, out, size)
}

fn insert_chunk(run: &mut Run, chunk: usize, size: usize) -> Result<(), Fault> {
    let (mut out, part) = (run.read(1)?, run.read(2)?);
    let at = usize::try_from(run.imm()).unwrap_or(0) % (run.width(0) / chunk) * chunk;

    out[at..at + chunk].copy_from_slice(&part[..chunk]);
    run.write_lanes(0, out, size)
}

fn extract_chunk(run: &mut Run, chunk: usize, size: usize) -> Result<(), Fault> {
    let a = run.read(1)?;
    let at = usize::try_from(run.imm()).unwrap_or(0) % (run.width(1) / chunk) * chunk;
    let mut out = [0; 64];

    out[..chunk].copy_from_slice(&a[at..at + chunk]);
    run.write_lanes(0, out, size)
}

fn insert_element(run: &mut Run, size: usize) -> Result<(), Fault> {
    let (first, last) = if run.places() == 3 {
        (1, 2)
    } else {
        (0, 1)
    };
    let mut out = run.read(first)?;
    let value = run.value(last)?;
    let at = usize::try_from(run.imm()).unwrap_or(0) % (16 / size);

    set_lane(&mut out, size, at, value);
    run.write(0, &out)
}

fn extract_element(run: &mut Run, size: usize) -> Result<(), Fault> {
    let a = run.read(1)?;
    let at = usize::try_from(run.imm()).unwrap_or(0) % (16 / size);
    let value = lane(&a, size, at);

    match run.operand(0) {
        Operand::Gpr(r) => {
            run.set_gpr(r, 8, value);
            Ok(())
        }
        _ => run.set(0, value),
    }
}

fn insert_single(run: &mut Run) -> Result<(), Fault> {
    let imm = run.imm();
    let (mut out, b) = run.sources()?;
    let from_memory = matches!(run.operand(run.places() - 1), Operand::Mem(_));
    let source = if from_memory {
        0
    } else {
        usize::try_from(imm >> 6 & 3).unwrap_or(0)
    };
    let to = usize::try_from(imm >> 4 & 3).unwrap_or(0);

    set_lane(&mut out, 4, to, lane(&b, 4, source));

    for i in 0..4 {
        if imm >> i & 1 != 0 {
            set_lane(&mut out, 4, i, 0);
        }
    }

    run.write(0, &out)
}

fn move_half(run: &mut Run, high: bool) -> Result<(), Fault> {
    let at = if high {
        8
    } else {
        0
    };

    if matches!(run.operand(0), Operand::Mem(_)) {
        let a = run.read(1)?;
        let address = run.address_of(0);

        return run.store(address, &a[at..at + 8]);
    }

    let (first, last) = if run.places() == 3 {
        (1, 2)
    } else {
        (0, 1)
    };
    let mut out = run.read(first)?;
    let part = run.read(last)?;

    out[at..at + 8].copy_from_slice(&part[..8]);
    run.write(0, &out)
}

/// `movhlps` (`high_to_low`) and `movlhps`.
fn move_across(run: &mut Run, high_to_low: bool) -> Result<(), Fault> {
    let (mut out, b) = run.sources()?;
    let (from, to) = if high_to_low {
        (8, 0)
    } else {
        (0, 8)
    };

    out[to..to + 8].copy_from_slice(&b[from..from + 8]);
    run.write(0, &out)
}

fn extend(run: &mut Run, from: usize, to: usize, is_signed: bool) -> Result<(), Fault> {
    let a = run.read(1)?;

    build(run, to, |i| {
        let value = lane(&a, from, i);

        if is_signed {
            signed(value, from).cast_unsigned() & low(to)
        } else {
            value
        }
    })
}

fn narrow(run: &mut Run, from: usize, to: usize, sat: Sat) -> Result<(), Fault> {
    let a = run.read(1)?;
    let count = run.width(1) / from;
    let mut out = [0; 64];
    let limit = 1i64 << (to * 8 - 1);

    for i in 0..count {
        let value = lane(&a, from, i);
        let narrowed = match sat {
            Sat::Wrap => value,
            Sat::Signed => signed(value, from).clamp(-limit, limit - 1).cast_unsigned(),
            Sat::Unsigned => value.min(low(to)),
        };

        set_lane(&mut out, to, i, narrowed & low(to));
    }

    if let Some((_, zero)) = run.insn.mask {
        let selected = run.lane_mask();

        if matches!(run.operand(0), Operand::Mem(_)) {
            let address = run.address_of(0);

            for i in 0..count {
                if selected >> i & 1 != 0 {
                    let at = address.wrapping_add(u64::try_from(i * to).unwrap_or(0));

                    run.store(at, &out[i * to..(i + 1) * to])?;
                }
            }

            return Ok(());
        }

        let old = if zero {
            [0; 64]
        } else {
            run.read(0)?
        };

        for i in 0..count {
            if selected >> i & 1 == 0 {
                let kept = lane(&old, to, i);

                set_lane(&mut out, to, i, kept);
            }
        }
    }

    run.write(0, &out)
}

fn bits_of_elements(run: &mut Run, source: usize, size: usize) -> Result<u64, Fault> {
    let a = run.read(source)?;

    Ok((0..run.width(source) / size).fold(0, |bits, i| {
        bits | u64::from(a[i * size + size - 1] >> 7) << i
    }))
}

fn test_mask(run: &mut Run, size: usize, when_zero: bool) -> Result<(), Fault> {
    let (a, b) = (run.read(1)?, run.read(2)?);
    let bits = (0..run.width(1) / size).fold(0, |bits, i| {
        let zero = lane(&a, size, i) & lane(&b, size, i) == 0;
        bits | u64::from(zero == when_zero) << i
    });

    write_mask(run, bits)
}

fn compare_integers(run: &mut Run, size: usize, unsigned: bool) -> Result<(), Fault> {
    let predicate = run.imm() & 7;
    let (a, b) = (run.read(1)?, run.read(2)?);
    let bits = (0..run.width(1) / size).fold(0, |bits, i| {
        let (x, y) = (lane(&a, size, i), lane(&b, size, i));
        let order = if unsigned {
            x.cmp(&y)
        } else {
            signed(x, size).cmp(&signed(y, size))
        };
        let holds = match predicate {
            0 => order.is_eq(),
            1 => order.is_lt(),
            2 => order.is_le(),
            3 => false,
            4 => order.is_ne(),
            5 => order.is_ge(),
            6 => order.is_gt(),
            _ => true,
        };

        bits | u64::from(holds) << i
    });

    write_mask(run, bits)
}

fn test_all(run: &mut Run) -> Result<(), Fault> {
    let (a, b) = (run.read(0)?, run.read(1)?);
    let width = run.width(0);
    let zero = (0..width).all(|i| a[i] & b[i] == 0);
    let carry = (0..width).all(|i| !a[i] & b[i] == 0);

    run.state.flags.0 &= !Flags::STATUS;
    run.state.flags.set(Flags::ZF, zero);
    run.state.flags.set(Flags::CF, carry);
    Ok(())
}

fn duplicate(run: &mut Run, kind: DupKind) -> Result<(), Fault> {
    let a = run.read(1)?;
    let (size, odd) = match kind {
        DupKind::Low64 => (8, 0),
        DupKind::OddF32 => (4, 1),
        DupKind::EvenF32 => (4, 0),
    };

    build(run, size, |i| lane(&a, size, i / 2 * 2 + odd))
}

/// The shapes left: everything that moves elements about.
pub(super) fn run(run: &mut Run, op: VOp) -> Result<(), Fault> {
    use VOp as V;

    match op {
        V::Pmaddwd => multiply_add(run, 2, false, false, false, 4),
        V::Pmaddubsw => multiply_add(run, 1, true, true, false, 2),
        V::DotAcc(Ty::I8) => multiply_add(run, 1, true, false, true, 4),
        V::DotAcc(_) => multiply_add(run, 2, false, false, true, 4),
        V::Psadbw => sum_differences(run),
        V::Mpsadbw => multiple_sums(run),
        V::Madd52(high) => multiply_52(run, high),
        V::MulEven(is_signed) => multiply_even(run, is_signed),
        V::Phminposuw => minimum_position(run),
        V::Unpack(high, ty) => unpack(run, high, element(ty)),
        V::Pack(from, unsigned) => pack(run, element(from), unsigned),
        V::Pshufd => shuffle_four(run, 4, 0),
        V::ShufHalf(high) => shuffle_four(
            run,
            2,
            if high {
                4
            } else {
                0
            },
        ),
        V::Shufps => shuffle_two_sources(run, 4),
        V::Shufpd => shuffle_two_sources(run, 8),
        V::Palignr => {
            let per = block(run);
            align(run, 1, per)
        }
        V::Valign(ty) => {
            let size = element(ty);
            let per = run.width(0) / size;

            align(run, size, per)
        }
        V::ByteShift(left) => byte_shift(run, left),
        V::BlendImm(ty) => blend_immediate(run, element(ty)),
        V::BlendVar(ty) => blend_variable(run, element(ty)),
        V::BlendMask(ty) => blend_mask(run, element(ty)),
        V::Pshufb => shuffle_bytes(run),
        V::Perm(ty) => permute(run, element(ty)),
        V::PermTwo(ty, indices) => permute_two(run, element(ty), indices),
        V::PermilImm(ty) => permute_within(run, element(ty)),
        V::Perm2x128 => permute_halves(run),
        V::Shuf128(_) => shuffle_blocks(run),
        V::Insert(chunk, ty) => {
            insert_chunk(run, usize::try_from(chunk).unwrap_or(32), element(ty))
        }
        V::Extract(chunk, ty) => {
            extract_chunk(run, usize::try_from(chunk).unwrap_or(32), element(ty))
        }
        V::Pinsr(ty) => insert_element(run, element(ty)),
        V::Pextr(ty) => extract_element(run, element(ty)),
        V::Insertps => insert_single(run),
        V::Extractps => {
            let a = run.read(1)?;
            let at = usize::try_from(run.imm() & 3).unwrap_or(0);

            run.set(0, lane(&a, 4, at))
        }
        V::MovHalf(high) => move_half(run, high),
        V::Movhlps => move_across(run, true),
        V::Movlhps => move_across(run, false),
        V::Extend(from, to, is_signed) => extend(run, element(from), element(to), is_signed),
        V::Narrow(from, to, sat) => narrow(run, element(from), element(to), sat),
        V::Movmsk(n) => {
            let bits = bits_of_elements(run, 1, usize::try_from(n).unwrap_or(8))?;
            run.set(0, bits)
        }
        V::VecToMask(ty) => {
            let bits = bits_of_elements(run, 1, element(ty))?;
            run.set(0, bits)
        }
        V::MaskToVec(ty) => {
            let size = element(ty);
            let bits = run.value(1)?;

            build(run, size, |i| {
                if bits >> i & 1 != 0 {
                    low(size)
                } else {
                    0
                }
            })
        }
        V::BroadcastMask(ty) => {
            let size = element(ty);
            // `mw2d` repeats 16 mask bits, `mb2q` 8.
            let value = run.value(1)?
                & if size == 4 {
                    0xffff
                } else {
                    0xff
                };

            build(run, size, |_| value)
        }
        V::Testm(ty, when_zero) => test_mask(run, element(ty), when_zero),
        V::IntCmp(ty, unsigned, _) => compare_integers(run, element(ty), unsigned),
        V::Ptest => test_all(run),
        V::Dup(kind) => duplicate(run, kind),
        V::Ternlog(ty) => {
            let size = element(ty);
            let table = run.imm();
            let (d, a, b) = (run.read(0)?, run.read(1)?, run.read(2)?);

            build(run, size, |i| {
                let (x, y, z) = (lane(&d, size, i), lane(&a, size, i), lane(&b, size, i));

                (0..8).fold(0, |r, case| {
                    if table >> case & 1 == 0 {
                        return r;
                    }

                    let pick = |v: u64, bit: u64| {
                        if case >> bit & 1 != 0 {
                            v
                        } else {
                            !v
                        }
                    };
                    r | pick(x, 2) & pick(y, 1) & pick(z, 0)
                }) & low(size)
            })
        }
        // Every other operation is dispatched by `vector::run` before this.
        _ => Err(Fault::Unsupported("this vector instruction")),
    }
}
