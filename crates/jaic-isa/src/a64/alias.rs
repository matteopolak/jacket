//! The other names Arm gives some encodings: `cmp a, b` is `subs` into the zero register.
use super::{Instruction, Operand, Size, named};

const ZR: Operand = Operand::Gpr(31);

/// Codes `eq` and `ne` differ in their low bit, as every pair of opposites does.
fn inverted(cond: Operand) -> Option<Operand> {
    match cond {
        // `al` and `nv` have no opposite.
        Operand::Cond(c) if c < 14 => Some(Operand::Cond(c ^ 1)),
        _ => None,
    }
}

fn immediate(operand: Operand) -> Option<i64> {
    match operand {
        Operand::Imm(value) => Some(value),
        _ => None,
    }
}

/// `value` if it is a bit position or count below `width`.
fn below(value: i64, width: i64) -> Option<i64> {
    (0..width).contains(&value).then_some(value)
}

/// The names that are only aliases, with no table row of their own.
pub(super) const ALIASES: &[&str] = &[
    "asr", "bfi", "bfxil", "cinc", "cinv", "cmn", "cmp", "cneg", "cset", "csetm", "lsl", "lsr",
    "mneg", "mov", "mul", "mvn", "neg", "negs", "ngc", "ngcs", "ror", "sbfiz", "sbfx", "smull",
    "sxtb", "sxth", "sxtl", "sxtl2", "sxtw", "tst", "ubfiz", "ubfx", "umull", "uxtb", "uxth",
    "uxtl", "uxtl2",
];

/// Whether `#asm ARM64` takes `name`.
#[must_use]
pub fn is_mnemonic(name: &str) -> bool {
    named(name).is_some() || ALIASES.contains(&name)
}

/// Whether `name` is another name of a general-register instruction. Some, such as `mul`,
/// also name a vector instruction, which is written with an arrangement.
#[must_use]
pub fn is_alias(name: &str) -> bool {
    ALIASES.contains(&name)
}

/// The base instruction and operands that `name` with `operands` stands for. A name with an
/// encoding of its own comes back unchanged. `None` for an unknown name or for operands an
/// alias cannot take.
#[must_use]
pub fn expand(
    name: &str,
    size: Size,
    operands: &[Operand],
) -> Option<(&'static Instruction, Vec<Operand>)> {
    let (base, operands) = if size.is_arrangement() {
        vector(name, operands)
    } else {
        let (base, mut operands) = scalar(name, size, operands)?;

        // `add d, a, b` is the shifted form, by nothing, and so is every alias of one.
        if matches!(
            base,
            "add"
                | "adds"
                | "sub"
                | "subs"
                | "and"
                | "ands"
                | "orr"
                | "eor"
                | "bic"
                | "bics"
                | "orn"
                | "eon"
        ) && matches!(operands[..], [_, _, Operand::Gpr(_)])
        {
            operands.push(Operand::Shift(0, 0));
        }

        (base, operands)
    };

    Some((named(base)?, operands))
}

fn vector<'a>(name: &'a str, operands: &[Operand]) -> (&'a str, Vec<Operand>) {
    let ops = operands.to_vec();

    match (name, operands) {
        ("mov", &[d, Operand::Vec(n)]) => ("orr", vec![d, Operand::Vec(n), Operand::Vec(n)]),
        ("mvn", _) => ("not", ops),
        ("sxtl" | "uxtl" | "sxtl2" | "uxtl2", &[d, n]) => {
            let long = match name {
                "sxtl" => "sshll",
                "uxtl" => "ushll",
                "sxtl2" => "sshll2",
                _ => "ushll2",
            };
            (long, vec![d, n, Operand::Imm(0)])
        }
        _ => (name, ops),
    }
}

fn scalar<'a>(name: &'a str, size: Size, operands: &[Operand]) -> Option<(&'a str, Vec<Operand>)> {
    use Operand::{Gpr, Imm, Vec as Vector};

    let ops = operands.to_vec();
    let width = i64::try_from(size.element() * 8).unwrap_or(64);
    let with_zero = |base: &'a str, at: usize| {
        let mut ops = ops.clone();

        ops.insert(at.min(ops.len()), ZR);
        Some((base, ops))
    };
    let field = |base: &'a str, d: Operand, n: Operand, immr: i64, imms: i64| {
        Some((base, vec![d, n, Imm(immr), Imm(imms)]))
    };

    match (name, operands) {
        ("cmp", _) => with_zero("subs", 0),
        ("cmn", _) => with_zero("adds", 0),
        ("tst", _) => with_zero("ands", 0),
        ("neg", _) => with_zero("sub", 1),
        ("negs", _) => with_zero("subs", 1),
        ("ngc", _) => with_zero("sbc", 1),
        ("ngcs", _) => with_zero("sbcs", 1),
        ("mvn", _) => with_zero("orn", 1),
        ("mul", &[d, a, b]) => Some(("madd", vec![d, a, b, ZR])),
        ("mneg", &[d, a, b]) => Some(("msub", vec![d, a, b, ZR])),
        ("smull", &[d, a, b]) => Some(("smaddl", vec![d, a, b, ZR])),
        ("umull", &[d, a, b]) => Some(("umaddl", vec![d, a, b, ZR])),
        ("mov", &[d, n @ Gpr(_)]) => Some(("orr", vec![d, ZR, n])),
        // The one instruction that makes this constant, if there is one.
        ("mov", &[d, Imm(value)]) => constant(d, size, value),
        ("cset", &[d, c]) => Some(("csinc", vec![d, ZR, ZR, inverted(c)?])),
        ("csetm", &[d, c]) => Some(("csinv", vec![d, ZR, ZR, inverted(c)?])),
        ("cinc", &[d, n, c]) => Some(("csinc", vec![d, n, n, inverted(c)?])),
        ("cinv", &[d, n, c]) => Some(("csinv", vec![d, n, n, inverted(c)?])),
        ("cneg", &[d, n, c]) => Some(("csneg", vec![d, n, n, inverted(c)?])),
        ("lsl", &[d, n, Imm(s)]) => {
            let s = below(s, width)?;
            field("ubfm", d, n, (width - s) % width, width - 1 - s)
        }
        ("lsr", &[d, n, Imm(s)]) => field("ubfm", d, n, below(s, width)?, width - 1),
        ("asr", &[d, n, Imm(s)]) => field("sbfm", d, n, below(s, width)?, width - 1),
        ("ror", &[d, n, Imm(s)]) => Some(("extr", vec![d, n, n, Imm(below(s, width)?)])),
        ("ubfx" | "sbfx" | "bfxil", &[d, n, lsb, count]) => {
            let (lsb, count) = (immediate(lsb)?, immediate(count)?);

            below(lsb, width)?;
            below(count - 1, width - lsb)?;
            let base = match name {
                "ubfx" => "ubfm",
                "sbfx" => "sbfm",
                _ => "bfm",
            };
            field(base, d, n, lsb, lsb + count - 1)
        }
        ("ubfiz" | "sbfiz" | "bfi", &[d, n, lsb, count]) => {
            let (lsb, count) = (immediate(lsb)?, immediate(count)?);

            below(lsb, width)?;
            below(count - 1, width - lsb)?;
            let base = match name {
                "ubfiz" => "ubfm",
                "sbfiz" => "sbfm",
                _ => "bfm",
            };
            field(base, d, n, (width - lsb) % width, count - 1)
        }
        ("uxtb", &[d, n]) if size == Size::W => field("ubfm", d, n, 0, 7),
        ("uxth", &[d, n]) if size == Size::W => field("ubfm", d, n, 0, 15),
        ("sxtb", &[d, n]) => field("sbfm", d, n, 0, 7),
        ("sxth", &[d, n]) => field("sbfm", d, n, 0, 15),
        ("sxtw", &[d, n]) if size == Size::X => field("sbfm", d, n, 0, 31),
        // A pair of vector registers is another encoding of `ldp` and `stp`.
        ("ldp", [Vector(_), ..]) => Some(("ldpv", ops)),
        ("stp", [Vector(_), ..]) => Some(("stpv", ops)),
        _ => Some((name, ops)),
    }
}

/// `mov d, value` as the one instruction that can: `movz`, `movn` or `orr` with a repeating
/// pattern. A constant none of them makes has no `mov`.
fn constant<'a>(d: Operand, size: Size, value: i64) -> Option<(&'a str, Vec<Operand>)> {
    let wide = size == Size::X;
    let bits = if wide {
        value.cast_unsigned()
    } else {
        let low = value.cast_unsigned() & 0xffff_ffff;

        // Only a constant that is 32 bits, signed or not.
        if value.cast_unsigned() >> 32 != 0 && value >> 31 != -1 {
            return None;
        }

        low
    };
    let halves: u8 = if wide {
        4
    } else {
        2
    };
    let all = if wide {
        u64::MAX
    } else {
        0xffff_ffff
    };

    for (base, pattern) in [("movz", bits), ("movn", !bits & all)] {
        for half in 0..halves {
            let shift = half * 16;

            if pattern & !(0xffff << shift) == 0 {
                let part = i64::try_from(pattern >> shift).ok()?;
                let mut ops = vec![d, Operand::Imm(part)];

                if half != 0 {
                    ops.push(Operand::Shift(0, shift));
                }

                return Some((base, ops));
            }
        }
    }

    logical_immediate(bits, wide).map(|_| ("orr", vec![d, ZR, Operand::Imm(bits.cast_signed())]))
}

/// The `N:immr:imms` fields that stand for `value`: a run of ones rotated within a block of
/// 2, 4, 8, 16, 32 or 64 bits that repeats across the register.
#[must_use]
pub fn logical_immediate(value: u64, wide: bool) -> Option<u32> {
    let value = if wide {
        value
    } else {
        // Both halves of the pattern, so one search serves.
        (value & 0xffff_ffff) | (value << 32)
    };

    if value == 0 || value == u64::MAX {
        return None;
    }

    let mut block = 64u32;

    while block > 2 {
        let half = block / 2;

        if value.rotate_right(half) != value {
            break;
        }

        block = half;
    }

    let mask = u64::MAX >> (64 - block);
    let pattern = value & mask;
    let ones = pattern.count_ones();
    let run = u64::MAX >> (64 - ones);
    // How far the run at the bottom must rotate right to give the pattern.
    let rotate = (0..block).find(|&r| {
        let turned = if r == 0 {
            run
        } else {
            (run >> r | run << (block - r)) & mask
        };
        turned == pattern
    })?;
    let n = u32::from(block == 64);
    let size = (!(block - 1) << 1) & 0x3f;

    Some(n << 12 | rotate << 6 | size | (ones - 1))
}
