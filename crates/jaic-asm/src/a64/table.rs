//! The bytes and the assembly text of the `jaic-isa` arm64 table's instructions.
//!
//! [`encode`] also says whether operands fit: it refuses a register of the wrong kind, an
//! immediate out of range and a table whose registers do not follow each other.
use jaic_isa::a64::{Enc, Instruction, Layout, Sem, VOp, Widen, logical_immediate};
pub use jaic_isa::a64::{Insn, Memory, Operand, Size};

/// Whether the size is of a vector register rather than a general one.
fn in_vector(size: Size) -> bool {
    !matches!(size, Size::X | Size::W)
}

fn gpr(o: Operand) -> Option<u32> {
    match o {
        Operand::Gpr(r) if r < 32 => Some(u32::from(r)),
        _ => None,
    }
}

fn vec(o: Operand) -> Option<u32> {
    match o {
        Operand::Vec(r) if r < 32 => Some(u32::from(r)),
        _ => None,
    }
}

/// An immediate in `range`.
fn imm(o: Operand, range: std::ops::Range<i64>) -> Option<u32> {
    match o {
        Operand::Imm(v) if range.contains(&v) => u32::try_from(v & 0xffff_ffff).ok(),
        _ => None,
    }
}

fn cond(o: Operand) -> Option<u32> {
    match o {
        Operand::Cond(c) if c < 16 => Some(u32::from(c)),
        _ => None,
    }
}

fn mem(o: Operand) -> Option<Memory> {
    match o {
        Operand::Mem(m) if m.base < 31 && m.index.is_none_or(|(r, _)| r < 31) => Some(m),
        _ => None,
    }
}

/// A base register and an offset that is a multiple of `scale` within `range` multiples.
fn scaled(m: Memory, scale: i32, range: std::ops::Range<i32>) -> Option<u32> {
    let fits = m.index.is_none() && m.offset % scale == 0 && range.contains(&(m.offset / scale));
    fits.then(|| u32::try_from((m.offset / scale) & 0x7fff_ffff).unwrap_or(0))
}

fn log2(bytes: usize) -> u32 {
    bytes.trailing_zeros()
}

/// The `Q` and `size` bits of a vector arrangement, where the encoding leaves them open.
fn arrangement(free: u32, size: Size) -> u32 {
    let q = u32::from(size.bytes() == 16) << 30;
    let elements = log2(size.element()) << 22;

    (q | elements) & free
}

/// The fields of one operand layout, over the fixed bits.
fn fields(insn: &Insn) -> Option<u32> {
    general_fields(insn)
        .or_else(|| immediate_fields(insn))
        .or_else(|| memory_fields(insn))
        .or_else(|| vector_fields(insn))
        .or_else(|| element_fields(insn))
}

/// Instructions on general registers only.
fn general_fields(insn: &Insn) -> Option<u32> {
    let Insn {
        enc,
        operands: ops,
        size,
        ..
    } = *insn;
    let at = |i: usize| ops.get(i).copied();
    let count = |n: usize| (ops.len() == n).then_some(());
    let width = i64::try_from(size.element() * 8).unwrap_or(64);

    Some(match enc.layout {
        Layout::R1 => {
            count(1)?;
            gpr(at(0)?)?
        }
        Layout::R2 => {
            count(2)?;
            gpr(at(0)?)? | gpr(at(1)?)? << 5
        }
        Layout::R3 => {
            count(3)?;
            gpr(at(0)?)? | gpr(at(1)?)? << 5 | gpr(at(2)?)? << 16
        }
        Layout::R4 => {
            count(4)?;
            gpr(at(0)?)? | gpr(at(1)?)? << 5 | gpr(at(2)?)? << 16 | gpr(at(3)?)? << 10
        }
        Layout::Shifted => {
            count(4)?;
            let Operand::Shift(kind, by) = at(3)? else {
                return None;
            };
            // `ror` is for the logical instructions only.
            let rotates = matches!(insn.instruction.sem, Sem::Logic(..));

            if i64::from(by) >= width || kind > 3 || (kind == 3 && !rotates) {
                return None;
            }

            gpr(at(0)?)?
                | gpr(at(1)?)? << 5
                | gpr(at(2)?)? << 16
                | u32::from(kind) << 22
                | u32::from(by) << 10
        }
        Layout::Imm12 => {
            count(3)?;
            let Operand::Imm(value) = at(2)? else {
                return None;
            };
            let (part, high) = if (0..4096).contains(&value) {
                (value, 0)
            } else if value.trailing_zeros() >= 12 && (0..4096).contains(&(value >> 12)) {
                (value >> 12, 1)
            } else {
                return None;
            };

            gpr(at(0)?)? | gpr(at(1)?)? << 5 | u32::try_from(part).ok()? << 10 | high << 22
        }
        Layout::LogicImm => {
            count(3)?;
            let Operand::Imm(value) = at(2)? else {
                return None;
            };
            let wide = size == Size::X;
            // A 32-bit pattern may be written as a signed number.
            let value = if wide {
                value.cast_unsigned()
            } else if value >> 32 == 0 || value >> 31 == -1 {
                value.cast_unsigned() & 0xffff_ffff
            } else {
                return None;
            };

            gpr(at(0)?)? | gpr(at(1)?)? << 5 | logical_immediate(value, wide)? << 10
        }
        Layout::MoveWide => {
            let by = match at(2) {
                None => 0,
                Some(Operand::Shift(0, by)) if by % 16 == 0 && i64::from(by) < width => by,
                _ => return None,
            };
            gpr(at(0)?)? | imm(at(1)?, 0..0x1_0000)? << 5 | u32::from(by / 16) << 21
        }
        _ => return None,
    })
}

/// Bitfields, conditions and the instructions with no register.
fn immediate_fields(insn: &Insn) -> Option<u32> {
    let Insn {
        enc,
        operands: ops,
        size,
        ..
    } = *insn;
    let free = enc.code.free;
    let at = |i: usize| ops.get(i).copied();
    let count = |n: usize| (ops.len() == n).then_some(());
    let width = i64::try_from(size.element() * 8).unwrap_or(64);

    Some(match enc.layout {
        Layout::Bitfield => {
            count(4)?;
            gpr(at(0)?)?
                | gpr(at(1)?)? << 5
                | imm(at(2)?, 0..width)? << 16
                | imm(at(3)?, 0..width)? << 10
        }
        Layout::Extr => {
            count(4)?;
            gpr(at(0)?)? | gpr(at(1)?)? << 5 | gpr(at(2)?)? << 16 | imm(at(3)?, 0..width)? << 10
        }
        Layout::CondCmpReg | Layout::CondCmpImm => {
            count(4)?;
            let second = if enc.layout == Layout::CondCmpReg {
                gpr(at(1)?)?
            } else {
                imm(at(1)?, 0..32)?
            };
            gpr(at(0)?)? << 5 | second << 16 | imm(at(2)?, 0..16)? | cond(at(3)?)? << 12
        }
        Layout::CondSel => {
            count(4)?;
            gpr(at(0)?)? | gpr(at(1)?)? << 5 | gpr(at(2)?)? << 16 | cond(at(3)?)? << 12
        }
        Layout::None => {
            count(0)?;
            // `isb` has an option field, `sy` unless said.
            0xf00 & free
        }
        Layout::Barrier => {
            count(1)?;
            imm(at(0)?, 1..16)? << 8
        }
        _ => return None,
    })
}

/// Loads, stores and atomics.
fn memory_fields(insn: &Insn) -> Option<u32> {
    let Insn {
        enc,
        operands: ops,
        size,
        ..
    } = *insn;
    let free = enc.code.free;
    let at = |i: usize| ops.get(i).copied();
    let count = |n: usize| (ops.len() == n).then_some(());
    let data = |i: usize| {
        if in_vector(size) {
            vec(at(i)?)
        } else {
            gpr(at(i)?)
        }
    };

    Some(match enc.layout {
        Layout::MemScaled => {
            count(2)?;
            let m = mem(at(1)?)?;
            let scale = i32::try_from(access_bytes(insn)).ok()?;

            data(0)? | u32::from(m.base) << 5 | scaled(m, scale, 0..4096)? << 10
        }
        Layout::MemUnscaled => {
            count(2)?;
            let m = mem(at(1)?)?;
            let offset = scaled(m, 1, -256..256)? & 0x1ff;

            data(0)? | u32::from(m.base) << 5 | offset << 12
        }
        Layout::MemRegister => {
            count(2)?;
            let m = mem(at(1)?)?;
            let (index, shift) = m.index?;
            let scale = log2(access_bytes(insn));

            if m.offset != 0 || (shift != 0 && u32::from(shift) != scale) {
                return None;
            }

            // For a byte access the `S` bit says `lsl #0` was written; it is left clear.
            let shifted = u32::from(shift != 0) << 12;
            // `option` 011: the index is a whole `x` register.
            let whole = 0x6000 & free;

            data(0)? | u32::from(m.base) << 5 | u32::from(index) << 16 | shifted | whole
        }
        Layout::Pair => {
            count(3)?;
            let m = mem(at(2)?)?;
            let scale = if insn.instruction.sem == Sem::LoadPair(true) {
                4
            } else {
                i32::try_from(size.element()).ok()?
            };
            let offset = scaled(m, scale, -64..64)? & 0x7f;

            data(0)? | data(1)? << 10 | u32::from(m.base) << 5 | offset << 15
        }
        Layout::MemBase => {
            count(2)?;
            let m = mem(at(1)?)?;

            scaled(m, 1, 0..1)?;
            gpr(at(0)?)? | u32::from(m.base) << 5
        }
        Layout::Atomic => {
            count(3)?;
            let m = mem(at(2)?)?;

            scaled(m, 1, 0..1)?;
            gpr(at(0)?)? << 16 | gpr(at(1)?)? | u32::from(m.base) << 5
        }
        Layout::Prefetch => {
            count(2)?;
            let m = mem(at(1)?)?;
            imm(at(0)?, 0..32)? | u32::from(m.base) << 5 | scaled(m, 8, 0..4096)? << 10
        }
        _ => return None,
    })
}

/// Instructions on vector registers.
fn vector_fields(insn: &Insn) -> Option<u32> {
    let Insn {
        enc,
        operands: ops,
        size,
        ..
    } = *insn;
    let free = enc.code.free;
    let at = |i: usize| ops.get(i).copied();
    let count = |n: usize| (ops.len() == n).then_some(());
    let width = i64::try_from(size.element() * 8).unwrap_or(64);

    Some(match enc.layout {
        Layout::V3 => {
            count(3)?;
            vec(at(0)?)? | vec(at(1)?)? << 5 | vec(at(2)?)? << 16 | arrangement(free, size)
        }
        Layout::V2 => {
            // A compare with zero may be written with its `0`.
            if ops.len() == 3 {
                imm(at(2)?, 0..1)?;
            } else {
                count(2)?;
            }

            vec(at(0)?)? | vec(at(1)?)? << 5 | arrangement(free, size)
        }
        Layout::ShiftRight => {
            count(3)?;
            let by = imm(at(2)?, 1..width + 1)?;
            let field = u32::try_from(width * 2).ok()? - by;

            vec(at(0)?)? | vec(at(1)?)? << 5 | field << 16 | (arrangement(free, size) & 1 << 30)
        }
        Layout::ShiftLeft => {
            count(3)?;
            let by = imm(at(2)?, 0..width)?;
            let field = u32::try_from(width).ok()? + by;

            vec(at(0)?)? | vec(at(1)?)? << 5 | field << 16 | (arrangement(free, size) & 1 << 30)
        }
        Layout::Ext => {
            count(4)?;
            let bytes = i64::try_from(size.bytes()).ok()?;

            vec(at(0)?)?
                | vec(at(1)?)? << 5
                | vec(at(2)?)? << 16
                | imm(at(3)?, 0..bytes)? << 11
                | arrangement(free, size)
        }
        Layout::Table1 | Layout::Table2 | Layout::Table3 | Layout::Table4 => {
            let registers = match enc.layout {
                Layout::Table1 => 1,
                Layout::Table2 => 2,
                Layout::Table3 => 3,
                _ => 4,
            };

            count(registers + 2)?;
            let first = vec(at(1)?)?;

            for i in 1..registers {
                if vec(at(1 + i)?)? != (first + u32::try_from(i).ok()?) % 32 {
                    return None;
                }
            }

            vec(at(0)?)? | first << 5 | vec(at(registers + 1)?)? << 16 | arrangement(free, size)
        }
        _ => return None,
    })
}

/// Vector instructions that name an element, an immediate or four registers.
fn element_fields(insn: &Insn) -> Option<u32> {
    let Insn {
        enc,
        operands: ops,
        size,
        ..
    } = *insn;
    let free = enc.code.free;
    let at = |i: usize| ops.get(i).copied();
    let count = |n: usize| (ops.len() == n).then_some(());

    Some(match enc.layout {
        Layout::DupElement => {
            count(3)?;
            let lanes = i64::try_from(16 / size.element()).ok()?;
            let log = log2(size.element());
            let field = imm(at(2)?, 0..lanes)? << (log + 1) | 1 << log;

            vec(at(0)?)? | vec(at(1)?)? << 5 | field << 16 | (arrangement(free, size) & 1 << 30)
        }
        Layout::DupGpr => {
            count(2)?;
            let field = 1 << log2(size.element());
            vec(at(0)?)? | gpr(at(1)?)? << 5 | field << 16 | (arrangement(free, size) & 1 << 30)
        }
        Layout::InsertGpr | Layout::InsertElement => {
            let lanes = i64::try_from(16 / size.element()).ok()?;
            let log = log2(size.element());
            let into = imm(at(1)?, 0..lanes)? << (log + 1) | 1 << log;
            let common = vec(at(0)?)? | into << 16;

            if enc.layout == Layout::InsertGpr {
                count(3)?;
                common | gpr(at(2)?)? << 5
            } else {
                count(4)?;
                common | vec(at(2)?)? << 5 | imm(at(3)?, 0..lanes)? << (11 + log)
            }
        }
        Layout::MoveElement => {
            count(3)?;
            let lanes = i64::try_from(16 / size.element()).ok()?;
            let log = log2(size.element());
            let field = imm(at(2)?, 0..lanes)? << (log + 1) | 1 << log;

            gpr(at(0)?)? | vec(at(1)?)? << 5 | field << 16
        }
        Layout::MoveImm => {
            let by = match at(2) {
                None => 0,
                Some(Operand::Shift(0, by))
                    if by % 8 == 0 && usize::from(by) < size.element() * 8 =>
                {
                    by
                }
                _ => return None,
            };
            let value = imm(at(1)?, 0..256)?;

            // `cmode` holds the shift in steps of 8.
            vec(at(0)?)?
                | (value >> 5) << 16
                | (value & 31) << 5
                | (u32::from(by / 8) << 13 & free)
                | (arrangement(free, size) & 1 << 30)
        }
        Layout::Across => {
            count(2)?;
            vec(at(0)?)? | vec(at(1)?)? << 5 | arrangement(free, size)
        }
        Layout::V4 => {
            count(4)?;
            vec(at(0)?)? | vec(at(1)?)? << 5 | vec(at(2)?)? << 16 | vec(at(3)?)? << 10
        }
        Layout::Xar => {
            count(4)?;
            vec(at(0)?)? | vec(at(1)?)? << 5 | vec(at(2)?)? << 16 | imm(at(3)?, 0..64)? << 10
        }
        _ => return None,
    })
}

/// The bytes a load or store moves.
fn access_bytes(insn: &Insn) -> usize {
    match insn.instruction.sem {
        Sem::Load(bytes, _) | Sem::Store(bytes) if bytes != 0 => usize::from(bytes),
        _ => insn.size.element(),
    }
}

/// The instruction's 32 bits, or `None` when these operands do not fit this encoding.
#[must_use]
pub fn encode(insn: &Insn) -> Option<u32> {
    if !insn.enc.sizes.has(insn.size) {
        return None;
    }

    Some(insn.enc.code.bits | fields(insn)?)
}

/// The first encoding of `instruction` these operands fit, and its bits.
#[must_use]
pub fn select(
    instruction: &'static Instruction,
    operands: &[Operand],
    size: Size,
) -> Option<(&'static Enc, u32)> {
    instruction.encodings.iter().find_map(|enc| {
        let bits = encode(&Insn {
            instruction,
            enc,
            operands,
            size,
        })?;
        Some((enc, bits))
    })
}

const CONDITIONS: [&str; 16] = [
    "eq", "ne", "cs", "cc", "mi", "pl", "vs", "vc", "hi", "ls", "ge", "lt", "gt", "le", "al", "nv",
];

const SHIFTS: [&str; 4] = ["lsl", "lsr", "asr", "ror"];

fn barrier(option: i64) -> String {
    let name = match option {
        15 => "sy",
        14 => "st",
        13 => "ld",
        11 => "ish",
        10 => "ishst",
        9 => "ishld",
        7 => "nsh",
        6 => "nshst",
        5 => "nshld",
        3 => "osh",
        2 => "oshst",
        1 => "oshld",
        _ => return format!("#{option}"),
    };
    name.to_owned()
}

/// `x3`, `w3`, `xzr`.
fn general(o: Operand, wide: bool) -> String {
    let letter = if wide {
        'x'
    } else {
        'w'
    };

    match o {
        Operand::Gpr(31) => format!("{letter}zr"),
        Operand::Gpr(r) => format!("{letter}{r}"),
        _ => "?".to_owned(),
    }
}

/// `v3.16b`.
fn shaped(o: Operand, arrangement: &str) -> String {
    match o {
        Operand::Vec(r) => format!("v{r}.{arrangement}"),
        _ => "?".to_owned(),
    }
}

/// `s3`, or `x3` when the data is in a general register.
fn scalar(o: Operand, size: Size) -> String {
    match o {
        Operand::Vec(r) => format!("{}{r}", size.suffix()),
        _ => general(o, size == Size::X),
    }
}

fn number(o: Operand) -> i64 {
    match o {
        Operand::Imm(v) => v,
        _ => 0,
    }
}

fn address(m: Memory) -> String {
    match m.index {
        Some((r, 0)) => format!("[x{}, x{r}]", m.base),
        Some((r, shift)) => format!("[x{}, x{r}, lsl #{shift}]", m.base),
        None if m.offset == 0 => format!("[x{}]", m.base),
        None => format!("[x{}, #{}]", m.base, m.offset),
    }
}

/// The arrangement with elements twice as wide, filling the register.
fn widened(size: Size) -> &'static str {
    match size.element() {
        1 => "8h",
        2 => "4s",
        4 => "2d",
        _ => "1q",
    }
}

/// The names Arm's assembly gives the operands.
fn operands(insn: &Insn) -> Vec<String> {
    let Insn {
        instruction,
        enc,
        operands: ops,
        size,
    } = *insn;
    let wide = size == Size::X;
    let suffix = size.suffix();
    let element = |size: Size| match size.element() {
        1 => "b",
        2 => "h",
        4 => "s",
        _ => "d",
    };
    let all = |f: &dyn Fn(usize, Operand) -> String| {
        ops.iter()
            .enumerate()
            .map(|(i, &o)| match o {
                Operand::Imm(v) => format!("#{v}"),
                Operand::Cond(c) => CONDITIONS[usize::from(c)].to_owned(),
                Operand::Shift(kind, by) => format!("{} #{by}", SHIFTS[usize::from(kind)]),
                Operand::Mem(m) => address(m),
                _ => f(i, o),
            })
            .collect::<Vec<_>>()
    };
    let sem = instruction.sem;

    match enc.layout {
        Layout::Barrier => vec![barrier(number(ops[0]))],
        Layout::Prefetch => {
            let Operand::Mem(m) = ops[1] else {
                return Vec::new();
            };
            vec![format!("#{}", number(ops[0])), address(m)]
        }
        Layout::MemScaled | Layout::MemUnscaled | Layout::MemRegister => {
            // A byte or halfword access names a `w` register, a signed one the destination.
            all(&|_, o| scalar(o, size))
        }
        Layout::Pair if sem == Sem::LoadPair(true) => all(&|_, o| general(o, true)),
        Layout::Pair | Layout::MemBase => all(&|_, o| scalar(o, size)),
        Layout::Atomic => all(&|_, o| general(o, wide)),
        Layout::V3 => match sem {
            Sem::Widen(op, _, high) => {
                let narrow = match (size.element(), high) {
                    (1, false) => "8b",
                    (1, true) => "16b",
                    (2, false) => "4h",
                    (2, true) => "8h",
                    (4, false) => "2s",
                    (4, true) => "4s",
                    (_, false) => "1d",
                    (_, true) => "2d",
                };
                let long = widened(size);
                let first = if op == Widen::AddWide {
                    long
                } else {
                    narrow
                };

                vec![
                    shaped(ops[0], long),
                    shaped(ops[1], first),
                    shaped(ops[2], narrow),
                ]
            }
            // SHA names two of its registers as whole 128-bit or 32-bit ones.
            Sem::Sha1(0..=2) => vec![
                scalar(ops[0], Size::Q),
                scalar(ops[1], Size::S),
                shaped(ops[2], "4s"),
            ],
            Sem::Sha256(0 | 1) => vec![
                scalar(ops[0], Size::Q),
                scalar(ops[1], Size::Q),
                shaped(ops[2], "4s"),
            ],
            Sem::Sha512(0 | 1) => vec![
                scalar(ops[0], Size::Q),
                scalar(ops[1], Size::Q),
                shaped(ops[2], "2d"),
            ],
            _ => all(&|_, o| shaped(o, suffix)),
        },
        Layout::V2 => match sem {
            Sem::Sha1(3) => all(&|_, o| scalar(o, Size::S)),
            Sem::Vector(VOp::Xtn(_) | VOp::SqXtn(_) | VOp::UqXtn(_) | VOp::SqXtun(_)) => {
                vec![shaped(ops[0], suffix), shaped(ops[1], widened(size))]
            }
            Sem::Vector(VOp::CmEq | VOp::CmGt | VOp::CmGe | VOp::CmLe | VOp::CmLt) => {
                vec![
                    shaped(ops[0], suffix),
                    shaped(ops[1], suffix),
                    "#0".to_owned(),
                ]
            }
            _ => all(&|_, o| shaped(o, suffix)),
        },
        Layout::V4 | Layout::Xar | Layout::Ext => all(&|_, o| shaped(o, suffix)),
        Layout::ShiftRight | Layout::ShiftLeft => {
            let (d, n) = match sem {
                Sem::Vector(VOp::Shrn(_)) => (suffix, widened(size)),
                Sem::Vector(VOp::Shll(..)) => (widened(size), suffix),
                _ => (suffix, suffix),
            };

            vec![
                shaped(ops[0], d),
                shaped(ops[1], n),
                format!("#{}", number(ops[2])),
            ]
        }
        Layout::Table1 | Layout::Table2 | Layout::Table3 | Layout::Table4 => {
            let table: Vec<_> = ops[1..ops.len() - 1]
                .iter()
                .map(|&o| shaped(o, "16b"))
                .collect();

            vec![
                shaped(ops[0], suffix),
                format!("{{{}}}", table.join(", ")),
                shaped(ops[ops.len() - 1], suffix),
            ]
        }
        Layout::DupElement => vec![
            shaped(ops[0], suffix),
            format!("{}[{}]", shaped(ops[1], element(size)), number(ops[2])),
        ],
        Layout::DupGpr => vec![shaped(ops[0], suffix), general(ops[1], size.element() == 8)],
        Layout::InsertGpr => vec![
            format!("{}[{}]", shaped(ops[0], suffix), number(ops[1])),
            general(ops[2], size.element() == 8),
        ],
        Layout::InsertElement => vec![
            format!("{}[{}]", shaped(ops[0], suffix), number(ops[1])),
            format!("{}[{}]", shaped(ops[2], suffix), number(ops[3])),
        ],
        Layout::MoveElement => {
            // `umov` fills a `w` below 64 bits; `smov` of a word fills an `x`.
            let x = size == Size::D || (sem == Sem::Vector(VOp::SMov) && size == Size::S);

            vec![
                general(ops[0], x),
                format!("{}[{}]", shaped(ops[1], suffix), number(ops[2])),
            ]
        }
        Layout::MoveImm => all(&|_, o| shaped(o, suffix)),
        Layout::Across => {
            let long = matches!(sem, Sem::Vector(VOp::SAddLv | VOp::UAddLv));
            let result = match size.element()
                * if long {
                    2
                } else {
                    1
                } {
                1 => Size::B,
                2 => Size::H,
                4 => Size::S,
                _ => Size::D,
            };

            vec![scalar(ops[0], result), shaped(ops[1], suffix)]
        }
        Layout::MoveWide => {
            let mut out = all(&|_, o| general(o, wide));

            out.truncate(3);
            out
        }
        // A shift by nothing is left unwritten.
        Layout::Shifted if ops[3] == Operand::Shift(0, 0) => {
            ops[..3].iter().map(|&o| general(o, wide)).collect()
        }
        _ => all(&|i, o| {
            let wide = match sem {
                // `smaddl x, w, w, x`.
                Sem::MulAddLong(..) => i == 0 || i == 3,
                // `crc32x w, w, x`.
                Sem::Crc(bytes, _) => i == 2 && bytes == 8,
                _ => wide,
            };
            general(o, wide)
        }),
    }
}

/// The instruction in Arm's assembly language.
#[must_use]
pub fn text(insn: &Insn) -> String {
    let name = match insn.instruction.name {
        "ldpv" => "ldp",
        "stpv" => "stp",
        other => other,
    };
    let operands = operands(insn);

    if operands.is_empty() {
        name.to_owned()
    } else {
        format!("{name} {}", operands.join(", "))
    }
}
