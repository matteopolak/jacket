//! A whole `#asm ARM64` block: its variables get registers, and its lines become the encoded
//! instructions the interpreter runs and the native backends place.
//!
//! No arm64 instruction here fixes a register, so each variable has one for the whole block.
//! The only demand is a table lookup's, whose registers follow each other.
use jaic_isa::a64::{Enc, Instruction, Layout, Sem, expand, flags, is_alias, named};
use jaic_isa::x64::block::{Bank, Error, ErrorKind, MemoryRef, Source, Variable};

use super::table::{Insn, Memory, Operand, Size, select};

/// One instruction line.
#[derive(Clone, Debug)]
pub struct Line<'a> {
    /// The mnemonic as written, without its size.
    pub name: &'a str,
    /// `.w`, `.4s` and the like, without the dot.
    pub suffix: Option<&'a str>,
    pub operands: &'a [Source],
    /// A condition written last (`eq`), as [`Operand::Cond`] numbers it.
    pub condition: Option<u8>,
    /// `lsl 3` written last: the kind (0 `lsl`, 1 `lsr`, 2 `asr`, 3 `ror`) and the amount.
    pub shift: Option<(u8, u8)>,
}

/// One encoded instruction.
#[derive(Clone, Debug)]
pub struct Op {
    pub instruction: &'static Instruction,
    pub enc: &'static Enc,
    pub operands: Vec<Operand>,
    pub size: Size,
    /// The instruction's 32 bits.
    pub word: u32,
}

impl Op {
    /// The instruction as the evaluator takes it.
    #[must_use]
    pub fn insn(&self) -> Insn<'_> {
        Insn {
            instruction: self.instruction,
            enc: self.enc,
            operands: &self.operands,
            size: self.size,
        }
    }
}

/// A variable's register.
#[derive(Clone, Copy, Debug)]
pub struct Slot {
    /// [`Bank::Gpr`] (`x`) or [`Bank::Vec`] (`v`).
    pub bank: Bank,
    /// The bytes of the variable.
    pub bytes: u16,
    /// A narrow value is sign-extended into its register.
    pub signed: bool,
    pub register: u8,
    pub written: bool,
    /// The block reads what the variable held before it.
    pub live_in: bool,
}

/// A block ready to run.
#[derive(Clone, Debug)]
pub struct Block {
    /// One slot per variable, in the order they were given.
    pub slots: Vec<Slot>,
    pub body: Vec<Op>,
    /// Reads or writes memory the compiler cannot see.
    pub memory: bool,
    /// Must run even if its results are unused.
    pub effects: bool,
}

/// `x16` to `x18` are the platform's and `x29` to `x31` the frame's.
const GPRS: [u8; 26] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28,
];

/// `v8` to `v15` are preserved by the ABI, so they come last.
const VECTORS: [u8; 32] = [
    0, 1, 2, 3, 4, 5, 6, 7, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 8, 9,
    10, 11, 12, 13, 14, 15,
];

/// Builds the block over `variables`.
///
/// # Errors
/// The first line no processor could run as written.
pub fn build(variables: &[Variable], lines: &[Line<'_>]) -> Result<Block, Error> {
    let registers = assign(variables, lines)?;
    let mut block = Block {
        slots: variables
            .iter()
            .zip(&registers)
            .map(|(v, &register)| Slot {
                bank: v.bank,
                bytes: v.bytes,
                signed: v.signed,
                register,
                written: false,
                live_in: false,
            })
            .collect(),
        body: Vec::with_capacity(lines.len()),
        memory: false,
        effects: false,
    };
    let mut seen = vec![false; variables.len()];
    let mut set = 0;

    for (number, line) in lines.iter().enumerate() {
        let failed = |kind, message: String, help: Option<String>| Error {
            line: number,
            kind,
            message,
            help,
        };
        let size = size(variables, line)
            .map_err(|(message, help)| failed(ErrorKind::Form, message, Some(help)))?;
        let mut operands: Vec<Operand> = Vec::with_capacity(line.operands.len() + 1);

        for &source in line.operands {
            operands.push(match source {
                Source::Var(v) if variables[v].bank == Bank::Vec => Operand::Vec(registers[v]),
                Source::Var(v) => Operand::Gpr(registers[v]),
                Source::Imm(value) => Operand::Imm(value),
                Source::Mem(m) => Operand::Mem(
                    memory(variables, &registers, m)
                        .map_err(|message| failed(ErrorKind::Operand, message.to_owned(), None))?,
                ),
            });
        }

        operands.extend(line.condition.map(Operand::Cond));
        operands.extend(line.shift.map(|(kind, by)| Operand::Shift(kind, by)));

        let Some((instruction, operands)) = expand(line.name, size, &operands) else {
            return Err(failed(
                ErrorKind::Form,
                format!("`{}` has no form that takes these operands", line.name),
                None,
            ));
        };
        let Some((enc, word)) = select(instruction, &operands, size) else {
            return Err(failed(
                ErrorKind::Form,
                format!(
                    "`{}.{}` has no form that takes these operands",
                    line.name,
                    size.suffix()
                ),
                Some(
                    "check the arrangement, the kind of each register and the range of an immediate"
                        .to_owned(),
                ),
            ));
        };
        let (read, written) = flags(instruction.sem, &operands);

        if read & !set != 0 {
            return Err(failed(
                ErrorKind::Flags,
                format!("`{}` reads a flag this block has not set", line.name),
                Some(
                    "flags do not last past a block: set them earlier in the same block".to_owned(),
                ),
            ));
        }

        set |= written;

        // Reads before writes, so that `add x, x, 1` reads what `x` held.
        let outputs = outputs(instruction.sem, enc.layout);

        for (position, operand) in operands.iter().enumerate() {
            let pure = outputs.contains(&position) && overwrites(instruction.sem, enc.layout);

            for (bank, register) in registers_of(*operand) {
                if let Some(v) = find(&block.slots, bank, register)
                    && !pure
                    && !seen[v]
                {
                    block.slots[v].live_in = true;
                }
            }
        }

        for (position, operand) in operands.iter().enumerate() {
            for (bank, register) in registers_of(*operand) {
                if let Some(v) = find(&block.slots, bank, register) {
                    seen[v] = true;
                    block.slots[v].written |= outputs.contains(&position);
                }
            }
        }

        let touches_memory = line.operands.iter().any(|o| matches!(o, Source::Mem(_)));

        block.memory |= touches_memory;
        block.effects |= touches_memory || matches!(instruction.sem, Sem::Barrier | Sem::Nop);
        block.body.push(Op {
            instruction,
            enc,
            operands,
            size,
            word,
        });
    }

    Ok(block)
}

/// The variable in `register`.
fn find(slots: &[Slot], bank: Bank, register: u8) -> Option<usize> {
    slots
        .iter()
        .position(|s| s.bank == bank && s.register == register)
}

/// The registers an operand names, an address's included.
fn registers_of(operand: Operand) -> impl Iterator<Item = (Bank, u8)> {
    let (first, second) = match operand {
        Operand::Gpr(r) => (Some((Bank::Gpr, r)), None),
        Operand::Vec(r) => (Some((Bank::Vec, r)), None),
        Operand::Mem(m) => (
            Some((Bank::Gpr, m.base)),
            m.index.map(|(r, _)| (Bank::Gpr, r)),
        ),
        Operand::Imm(_) | Operand::Shift(..) | Operand::Cond(_) => (None, None),
    };

    first.into_iter().chain(second)
}

/// The operand positions an instruction writes.
fn outputs(sem: Sem, layout: Layout) -> &'static [usize] {
    match sem {
        Sem::Store(_)
        | Sem::StorePair
        | Sem::StoreRelease(_)
        | Sem::Prefetch
        | Sem::CondCmp(_)
        | Sem::Nop
        | Sem::Barrier => &[],
        Sem::LoadPair(_) => &[0, 1],
        // `ldadd s, t, [n]` gives the old value in `t`.
        Sem::Atomic(..) => &[1],
        _ if layout == Layout::None => &[],
        _ => &[0],
    }
}

/// Whether an instruction writes its destination without reading it. A vector instruction
/// may keep part of it, so only the ones known not to are listed.
fn overwrites(sem: Sem, layout: Layout) -> bool {
    matches!(
        sem,
        Sem::AddSub(..)
            | Sem::Carry(..)
            | Sem::Logic(..)
            | Sem::MoveWide(0 | 2)
            | Sem::Bitfield(0 | 2)
            | Sem::Extr
            | Sem::ShiftReg(_)
            | Sem::Div(_)
            | Sem::Crc(..)
            | Sem::Rbit
            | Sem::Rev(_)
            | Sem::Clz
            | Sem::Cls
            | Sem::MulAdd(_)
            | Sem::MulAddLong(..)
            | Sem::MulHigh(_)
            | Sem::CondSel(..)
            | Sem::Load(..)
            | Sem::LoadPair(_)
            | Sem::LoadAcquire(_)
            | Sem::Atomic(..)
    ) || matches!(layout, Layout::DupElement | Layout::DupGpr)
}

/// The size of a line, or a message and its help.
fn size(variables: &[Variable], line: &Line<'_>) -> Result<Size, (String, String)> {
    // The sizes some form of the name takes. An alias takes its base instruction's: a name
    // that is both, such as `mul`, is the alias unless it is given an arrangement.
    let general_alias = is_alias(line.name) && matches!(line.suffix, None | Some("w" | "x"));
    let own = named(line.name).filter(|_| !general_alias);
    let sizes: Vec<Size> = own.map_or_else(Vec::new, |instruction| {
        Size::ALL
            .into_iter()
            .filter(|&s| instruction.encodings.iter().any(|e| e.sizes.has(s)))
            .collect()
    });
    let general = |s: &Size| matches!(s, Size::W | Size::X);
    let vector_only = !sizes.is_empty() && !sizes.iter().any(general);

    if let Some(suffix) = line.suffix {
        let found = Size::ALL.into_iter().find(|s| s.suffix() == suffix);

        return match found {
            Some(size) if sizes.is_empty() || sizes.contains(&size) => Ok(size),
            // A width x86 writes, or a register width on an instruction of the other kind.
            _ => Err((
                format!("`{}` has no `.{suffix}` form on arm64", line.name),
                if vector_only {
                    format!(
                        "give the arrangement, such as `{}.{}`",
                        line.name,
                        sizes.last().map_or("4s", |s| s.suffix())
                    )
                } else {
                    format!(
                        "arm64 writes `{0}.w` for 32 bits and `{0}.x` for 64 (`.d` and `.q` name vector registers)",
                        line.name
                    )
                },
            )),
        };
    }

    if let [only] = sizes[..] {
        return Ok(only);
    }

    if vector_only {
        return Err((
            format!("`{}` needs an arrangement", line.name),
            format!(
                "write the lanes after the name, such as `{}.{}`",
                line.name,
                sizes.last().map_or("4s", |s| s.suffix())
            ),
        ));
    }

    // A load or store of a vector variable moves the whole of it.
    let vector = line.operands.first().and_then(|o| match *o {
        Source::Var(v) if variables[v].bank == Bank::Vec => Some(variables[v].bytes),
        _ => None,
    });

    if let Some(bytes) = vector {
        return Ok(match bytes {
            4 => Size::S,
            8 => Size::D,
            _ => Size::Q,
        });
    }

    let narrow = line
        .operands
        .iter()
        .any(|o| matches!(*o, Source::Var(v) if variables[v].natural && variables[v].bytes <= 4));

    Ok(
        if narrow && (sizes.is_empty() || sizes.contains(&Size::W)) {
            Size::W
        } else if sizes.is_empty() || sizes.contains(&Size::X) {
            Size::X
        } else {
            Size::W
        },
    )
}

fn memory(variables: &[Variable], registers: &[u8], m: MemoryRef) -> Result<Memory, &'static str> {
    let general = |v: usize| {
        (variables[v].bank == Bank::Gpr)
            .then(|| registers[v])
            .ok_or("an address is made of integer variables")
    };
    let Some(base) = m.base else {
        return Err("an arm64 address needs a variable as its base");
    };
    let index = match m.index {
        Some((v, scale)) => Some((
            general(v)?,
            u8::try_from(scale.trailing_zeros()).unwrap_or(0),
        )),
        None => None,
    };

    Ok(Memory {
        base: general(base)?,
        index,
        offset: m.disp,
    })
}

/// A register for each variable, the registers of a table lookup first: they follow each other.
fn assign(variables: &[Variable], lines: &[Line<'_>]) -> Result<Vec<u8>, Error> {
    let mut registers: Vec<Option<u8>> = vec![None; variables.len()];

    for (number, line) in lines.iter().enumerate() {
        if !matches!(line.name, "tbl" | "tbx") || line.operands.len() < 3 {
            continue;
        }

        let table = &line.operands[1..line.operands.len() - 1];
        let vectors: Vec<usize> = table
            .iter()
            .filter_map(|o| match *o {
                Source::Var(v) if variables[v].bank == Bank::Vec => Some(v),
                _ => None,
            })
            .collect();

        if vectors.len() != table.len() {
            continue;
        }

        let taken = |registers: &[Option<u8>], r: u8| {
            registers
                .iter()
                .zip(variables)
                .any(|(&held, v)| v.bank == Bank::Vec && held == Some(r))
        };
        // A table already placed by an earlier line must be in order.
        let start = registers[vectors[0]].or_else(|| {
            (0..32u8).find(|&start| {
                (0..vectors.len())
                    .all(|i| u8::try_from(i).is_ok_and(|i| !taken(&registers, (start + i) % 32)))
            })
        });
        let placed = start.is_some_and(|start| {
            vectors.iter().enumerate().all(|(i, &v)| {
                let wanted = u8::try_from(i).map_or(0, |i| (start + i) % 32);

                match registers[v] {
                    Some(held) => held == wanted,
                    None if !taken(&registers, wanted) => {
                        registers[v] = Some(wanted);
                        true
                    }
                    None => false,
                }
            })
        });

        if !placed {
            return Err(Error {
                line: number,
                kind: ErrorKind::Registers,
                message: "the registers of this table cannot follow each other".to_owned(),
                help: Some(
                    "give each table of the block its own variables, each named once".to_owned(),
                ),
            });
        }
    }

    for (v, variable) in variables.iter().enumerate() {
        if registers[v].is_some() {
            continue;
        }

        let pool: &[u8] = if variable.bank == Bank::Vec {
            &VECTORS
        } else {
            &GPRS
        };
        let free = pool.iter().copied().find(|&r| {
            !registers
                .iter()
                .zip(variables)
                .any(|(&held, other)| other.bank == variable.bank && held == Some(r))
        });
        let Some(register) = free else {
            return Err(Error {
                line: lines.len().saturating_sub(1),
                kind: ErrorKind::Registers,
                message: "this block names more variables than the processor has registers"
                    .to_owned(),
                help: Some("split the block".to_owned()),
            });
        };

        registers[v] = Some(register);
    }

    Ok(registers
        .into_iter()
        .map(Option::unwrap_or_default)
        .collect())
}
