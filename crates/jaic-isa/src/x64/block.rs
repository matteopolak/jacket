//! A whole `#asm` block: its variables get registers, and its lines become the instructions
//! the interpreter runs and the native backends encode.
//!
//! Registers are assigned once for the block. An instruction that demands a particular register
//! (`mul`, a shift by `cl`, `cpuid`) gets it by exchanging registers around it, so two such
//! demands never conflict.
mod inputs;
mod registers;
mod run;
mod sizes;

pub use registers::takes_vector_register;
use sizes::{default_size, sizes_from};

use super::plan::{SYSCALL_ARGUMENTS, demands, extension_sizes, writes};
use super::select::select_in;
use super::{
    Address, Arg, Instruction, Operand, Sem, Space, Width, lengths, mmx, named, operands, select,
};

/// What holds a value.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bank {
    Gpr,
    /// `xmm`, `ymm` or `zmm`.
    Vec,
    Mmx,
    Mask,
}

/// A variable or declared register the block names.
#[derive(Clone, Copy, Debug)]
pub struct Variable {
    pub bank: Bank,
    /// The bytes of its storage.
    pub bytes: u16,
    /// Whether a narrow value is sign-extended into its register.
    pub signed: bool,
    /// A program variable, whose size sets the operation's when no suffix does.
    pub natural: bool,
    /// The register a `=== name` asks for.
    pub pin: Option<u8>,
}

/// A memory operand over variables.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct MemoryRef {
    pub base: Option<usize>,
    /// A variable and its scale.
    pub index: Option<(usize, u8)>,
    pub disp: i32,
    /// `[mem]!`
    pub broadcast: bool,
}

/// An operand as a line writes it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Source {
    Var(usize),
    Imm(i64),
    Mem(MemoryRef),
}

/// One instruction line.
#[derive(Clone, Debug)]
pub struct Line<'a> {
    pub instruction: &'static Instruction,
    /// The mnemonic as written, which for `movzx` and `movsx` names the sizes.
    pub written: &'a str,
    /// `.q`, `.y` and the like, without the dot.
    pub suffix: Option<&'a str>,
    /// The operand size in bytes that a `?T` suffix gives.
    pub dynamic: Option<u16>,
    pub operands: Vec<Source>,
    /// The write mask variable, and whether it zeroes.
    pub mask: Option<(usize, bool)>,
    /// `!`, `!n`, `!d`, `!u` or `!z`: the rounding mode, as [`super::Insn::round`].
    pub round: Option<u8>,
}

/// What the block's feature names decide.
#[derive(Clone, Copy, Debug)]
pub struct Config {
    /// An `AVX` name: legacy vector spellings take their VEX encoding.
    pub vex: bool,
    /// The vector length in bytes of a line without a size.
    pub length: u16,
}

/// One instruction with its registers.
#[derive(Clone, Debug)]
pub struct Op {
    pub instruction: &'static Instruction,
    pub enc: &'static super::Enc,
    pub operands: Vec<Operand>,
    pub size: u16,
    pub length: u16,
    pub mask: Option<(u8, bool)>,
    pub broadcast: bool,
    pub round: Option<u8>,
}

impl Op {
    /// The instruction as the encoder and the evaluator take it.
    #[must_use]
    pub fn insn(&self) -> super::Insn<'_> {
        super::Insn {
            instruction: self.instruction,
            enc: self.enc,
            operands: &self.operands,
            size: self.size,
            length: self.length,
            mask: self.mask,
            broadcast: self.broadcast,
            round: self.round,
        }
    }
}

/// A variable's register.
#[derive(Clone, Copy, Debug)]
pub struct Slot {
    pub bank: Bank,
    /// The bytes of the variable.
    pub bytes: u16,
    pub signed: bool,
    pub register: u8,
    /// The bytes of the register the block works on.
    pub width: u16,
    pub written: bool,
    /// A VEX or EVEX write also clears what the variable holds past `width`.
    pub clears_above: bool,
    /// Where the value is in the context the block reads itself: `ymm`, `zmm`, mask and MMX
    /// registers, and the general-purpose inputs there was no register for. The others are
    /// register operands of the block.
    pub context: Option<u32>,
    /// No instruction or pin cares which register this is, so a backend may choose.
    pub free: bool,
    /// The block reads what the variable held before it: false when its first use
    /// overwrites it whole.
    pub live_in: bool,
}

/// A block ready to run.
#[derive(Clone, Debug)]
pub struct Block {
    /// One slot per variable, in the order they were given.
    pub slots: Vec<Slot>,
    pub body: Vec<Op>,
    /// Loads the context slots into their registers.
    pub prologue: Vec<Op>,
    /// Stores the context slots back.
    pub epilogue: Vec<Op>,
    /// The register holding the context's address, when a slot is in the context.
    pub context_register: Option<u8>,
    pub context_size: u32,
    /// Reads or writes memory the compiler cannot see.
    pub memory: bool,
    /// Must run even if its results are unused.
    pub effects: bool,
    /// Writes a `ymm` or `zmm` register.
    pub wide: bool,
    /// Uses `mm` registers.
    pub mmx: bool,
}

/// Why a block cannot be built.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    /// The index of the line at fault.
    pub line: usize,
    pub kind: ErrorKind,
    pub message: String,
    pub help: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    /// No encoding takes these operands.
    Form,
    /// A flag is read that the block never set.
    Flags,
    /// More registers than the processor has, or one asked for twice.
    Registers,
    /// An operand of the wrong kind.
    Operand,
    /// No form of the instruction has that many operands.
    Count,
    /// An immediate no encoding has room for.
    Immediate,
    /// Something other than a mask register where one is needed.
    Mask,
}

/// General registers by preference: `rsp`, `rbp` and `rbx` are never assigned (backends
/// reserve them), and the registers instructions demand come late.
const GPR_ORDER: [u8; 13] = [8, 9, 10, 11, 6, 7, 2, 1, 0, 12, 13, 14, 15];

/// `xmm0` is last: some instructions demand it.
const VEC_ORDER: [u8; 32] = [
    1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 0, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25,
    26, 27, 28, 29, 30, 31,
];

const MMX_ORDER: [u8; 8] = [0, 1, 2, 3, 4, 5, 6, 7];
const MASK_ORDER: [u8; 8] = [1, 2, 3, 4, 5, 6, 7, 0];

/// The size in bytes a suffix gives a general-purpose operand.
fn operand_size(suffix: &str) -> Option<u16> {
    Some(match suffix {
        "b" | "8" => 1,
        "w" | "16" => 2,
        "d" | "32" => 4,
        "q" | "64" => 8,
        _ => return None,
    })
}

struct Builder<'v> {
    variables: &'v [Variable],
    config: Config,
    slots: Vec<Slot>,
    body: Vec<Op>,
    /// Flags the block has set, as `RFLAGS` bits.
    flags: u64,
    memory: bool,
    effects: bool,
    wide: bool,
    mmx: bool,
    /// Registers instructions demand, by bank (`Gpr`, `Vec`).
    demanded: [u32; 2],
    /// The direction flag counts downwards at this point.
    down: bool,
    /// The register holding the context's address, chosen early when an input lives there.
    context_register: Option<u8>,
    /// The bytes of context the inputs that live there take.
    spilled: u32,
    /// Registers that were exchanged around an instruction, by bank (`Gpr`, `Vec`).
    exchanged: [u32; 2],
}

/// An error at the line being built; the line number is filled in by the caller.
fn error(kind: ErrorKind, message: impl Into<String>) -> Error {
    Error {
        line: 0,
        kind,
        message: message.into(),
        help: None,
    }
}

fn helped(kind: ErrorKind, message: impl Into<String>, help: impl Into<String>) -> Error {
    Error {
        help: Some(help.into()),
        ..error(kind, message)
    }
}

/// Builds a block.
///
/// # Errors
/// The first line no processor could run as written.
pub fn build(config: Config, variables: &[Variable], lines: &[Line<'_>]) -> Result<Block, Error> {
    let mut builder = Builder {
        variables,
        config,
        slots: Vec::new(),
        body: Vec::new(),
        flags: 0,
        memory: false,
        effects: false,
        wide: false,
        mmx: false,
        demanded: [0; 2],
        down: false,
        context_register: None,
        spilled: 0,
        exchanged: [0; 2],
    };

    builder.assign(lines)?;

    for (number, line) in lines.iter().enumerate() {
        builder.line(line).map_err(|e| Error {
            line: number,
            ..e
        })?;
    }

    builder.finish(lines.len().saturating_sub(1))
}

impl Builder<'_> {
    /// Gives every variable a register: the one pinned or demanded where free.
    fn assign(&mut self, lines: &[Line<'_>]) -> Result<(), Error> {
        let mut wanted: Vec<Option<u8>> = self.variables.iter().map(|v| v.pin).collect();

        for line in lines {
            for demand in demands(line) {
                let bank = usize::from(demand.bank == Bank::Vec);

                self.demanded[bank] |= 1 << demand.register;

                if let Some(Source::Var(v)) = line.operands.get(demand.position)
                    && wanted[*v].is_none()
                {
                    wanted[*v] = Some(demand.register);
                }
            }
        }

        let spilled = self.spills(lines, &wanted);
        let mut taken = [0u64; 4];
        let mut registers: Vec<Option<u8>> = vec![None; self.variables.len()];
        let order = |bank: Bank| -> &'static [u8] {
            match bank {
                Bank::Gpr => &GPR_ORDER,
                Bank::Vec => &VEC_ORDER,
                Bank::Mmx => &MMX_ORDER,
                Bank::Mask => &MASK_ORDER,
            }
        };

        for (at, variable) in self.variables.iter().enumerate() {
            let bank = variable.bank as usize;

            if let Some(register) = wanted[at]
                && order(variable.bank).contains(&register)
                && taken[bank] >> register & 1 == 0
            {
                taken[bank] |= 1 << register;
                registers[at] = Some(register);
            }
        }

        if !spilled.is_empty() {
            // The context's address takes a register no instruction demands.
            let bank = Bank::Gpr as usize;
            let free = GPR_ORDER
                .iter()
                .copied()
                .find(|&r| (taken[bank] >> r | u64::from(self.demanded[0]) >> r) & 1 == 0);

            if let Some(free) = free {
                taken[bank] |= 1 << free;
                self.context_register = Some(free);
            }
        }

        for (at, variable) in self.variables.iter().enumerate() {
            let bank = variable.bank as usize;
            let mut context = None;
            let register = match registers[at] {
                _ if spilled.contains(&at) && self.context_register.is_some() => {
                    context = Some(self.spilled);
                    self.spilled += 64;
                    0
                }
                Some(register) => register,
                None => {
                    let free = order(variable.bank)
                        .iter()
                        .copied()
                        .find(|&r| taken[bank] >> r & 1 == 0);
                    let Some(free) = free else {
                        return Err(error(
                            ErrorKind::Registers,
                            "this block uses more registers than the processor has",
                        ));
                    };

                    taken[bank] |= 1 << free;
                    free
                }
            };

            self.slots.push(Slot {
                bank: variable.bank,
                bytes: variable.bytes,
                signed: variable.signed,
                register,
                width: 0,
                written: false,
                clears_above: false,
                context,
                free: false,
                live_in: !self.overwrites_first(at, lines),
            });
        }

        Ok(())
    }

    fn register_operand(&self, bank: Bank, register: u8) -> Operand {
        match bank {
            Bank::Gpr => Operand::Gpr(register),
            Bank::Vec | Bank::Mmx => Operand::Vec(register),
            Bank::Mask => Operand::Mask(register),
        }
    }

    /// Records that the block works on `width` bytes of variable `v`.
    fn touch(&mut self, v: usize, width: u16, written: bool, legacy: bool) {
        let slot = &mut self.slots[v];
        let width = match slot.bank {
            Bank::Gpr | Bank::Mmx | Bank::Mask => 8,
            Bank::Vec => width.max(16),
        };

        slot.width = slot.width.max(width);
        slot.written |= written;
        slot.clears_above |= written && !legacy && slot.bank == Bank::Vec;
    }

    /// The instruction a line means: the VEX spelling in an AVX block.
    fn spelled(&self, line: &Line<'_>) -> &'static Instruction {
        // `.y` and `.z` exist only in the VEX and EVEX encodings.
        let wide = matches!(line.suffix, Some("y" | "z"));

        spelled(line.instruction, self.config.vex || wide)
    }

    /// The general-purpose operand size in bytes of a line.
    fn size(&self, line: &Line<'_>) -> Result<u16, Error> {
        if let Some(bytes) = line.dynamic {
            return Ok(bytes);
        }

        if let Some(suffix) = line.suffix
            && let Some(bytes) = operand_size(suffix)
        {
            return Ok(bytes);
        }

        let natural = line
            .operands
            .iter()
            .enumerate()
            .filter(|(i, _)| sizes_from(line.instruction.sem()).contains(i))
            .find_map(|(_, o)| match o {
                Source::Var(v) if self.variables[*v].natural => Some(self.variables[*v].bytes),
                _ => None,
            });

        Ok(natural.unwrap_or_else(|| default_size(line.instruction)))
    }

    fn line(&mut self, line: &Line<'_>) -> Result<(), Error> {
        let instruction = self.spelled(line);
        let sem = instruction.sem();

        // The processor's `bswap` has no 16-bit form. A rotate by eight swaps the two bytes,
        // and is what the line is, flags included.
        if sem == Sem::Core(super::Op::Bswap)
            && line.operands.len() == 1
            && self.size(line)? == 2
            && let Some(rotate) = named("ror")
        {
            return self.line(&Line {
                instruction: rotate,
                suffix: Some("w"),
                dynamic: None,
                operands: vec![line.operands[0], Source::Imm(8)],
                ..line.clone()
            });
        }

        self.check_flags(sem, &instruction.name)?;

        self.check_string_compare(line, sem)?;

        let demanded = demands(line);

        // A register the instruction fixes holds 32 bits or more of it: a narrower variable
        // would silently lose the rest.
        if matches!(
            sem,
            Sem::Core(super::Op::Cpuid | super::Op::Rdtsc | super::Op::Rdtscp)
                | Sem::Scalar(super::XOp::Xgetbv)
        ) {
            for demand in demanded.iter().filter(|d| d.implicit) {
                if let Some(&Source::Var(v)) = line.operands.get(demand.position)
                    && self.variables[v].bytes < 4
                {
                    return Err(error(
                        ErrorKind::Operand,
                        format!(
                            "operand {} of `{}` takes a 32- or 64-bit integer",
                            demand.position + 1,
                            line.written
                        ),
                    ));
                }
            }
        }

        // Exchange registers until each demanded one holds its variable.
        let mut at: Vec<u8> = self.slots.iter().map(|s| s.register).collect();
        let mut swaps = Vec::new();

        for demand in &demanded {
            let Some(&Source::Var(v)) = line.operands.get(demand.position) else {
                return Err(error(
                    ErrorKind::Operand,
                    format!(
                        "operand {} of `{}` must be a variable",
                        demand.position + 1,
                        line.written
                    ),
                ));
            };
            let bank = self.variables[v].bank;

            if bank != demand.bank {
                return Err(error(
                    ErrorKind::Operand,
                    format!(
                        "operand {} of `{}` is in the wrong kind of register",
                        demand.position + 1,
                        line.written
                    ),
                ));
            }

            let (now, wanted) = (at[v], demand.register);

            if now != wanted {
                if demanded.iter().any(|other| {
                    other.position != demand.position
                        && other.bank == bank
                        && line.operands.get(other.position) == Some(&Source::Var(v))
                }) {
                    return Err(error(
                        ErrorKind::Registers,
                        format!(
                            "`{}` needs one variable in two registers: use two variables",
                            line.written
                        ),
                    ));
                }

                for (w, register) in at.iter_mut().enumerate() {
                    if w != v && self.variables[w].bank == bank && *register == wanted {
                        *register = now;
                    }
                }

                at[v] = wanted;
                swaps.push((bank, now, wanted));
            }

            self.touch(v, 16, demand.written, true);
        }

        if matches!(sem, Sem::Core(super::Op::Syscall)) {
            let pinned = |source: &Source| {
                matches!(*source, Source::Var(v) if self.variables[v]
                    .pin
                    .is_some_and(|p| SYSCALL_ARGUMENTS.contains(&p)))
            };

            if !line.operands.iter().skip(3).all(pinned) {
                return Err(helped(
                    ErrorKind::Operand,
                    "a `syscall` argument must be a register pinned to di, si, d, 10, 8 or 9",
                    "pin the register first, as in `mov.q arg: gpr === di, value;`, then name `arg` after the first three operands",
                ));
            }
        }

        // Implicit operands leave the instruction's own list.
        let mut sources: Vec<Source> = line
            .operands
            .iter()
            .enumerate()
            .filter(|(i, _)| !demanded.iter().any(|d| d.position == *i && d.implicit))
            // `syscall` itself has no operands.
            .filter(|_| !matches!(sem, Sem::Core(super::Op::Syscall)))
            .map(|(_, &s)| s)
            .collect();

        complete(sem, &mut sources);

        for &(bank, a, b) in &swaps {
            self.exchanged[usize::from(bank == Bank::Vec)] |= 1 << a | 1 << b;
            self.exchange(bank, a, b)?;
        }

        self.emit(line, instruction, &sources, &at)?;

        for &(bank, a, b) in swaps.iter().rev() {
            self.exchange(bank, a, b)?;
        }

        Ok(())
    }

    fn check_flags(&mut self, sem: Sem, name: &str) -> Result<(), Error> {
        let used = super::flags(sem);
        let missing = used.read & !self.flags & super::Flags::STATUS;

        if missing != 0 {
            return Err(helped(
                ErrorKind::Flags,
                format!("`{name}` reads a flag this block has not set"),
                "flags do not last past a block: set them earlier in the same block",
            ));
        }

        self.flags |= used.written;
        self.flags &= !used.undefined;
        Ok(())
    }

    /// Picks the encoding and records the instruction, with registers from `at`.
    fn emit(
        &mut self,
        line: &Line<'_>,
        instruction: &'static Instruction,
        sources: &[Source],
        at: &[u8],
    ) -> Result<(), Error> {
        let sem = instruction.sem();
        let mut size = self.size(line)?;
        let extension = extension_sizes(sem, line.written)?;
        let mmx_line = line
            .operands
            .iter()
            .any(|o| matches!(o, Source::Var(v) if self.variables[*v].bank == Bank::Mmx));

        if let Some((_, to)) = extension {
            size = to;
        }

        let mask = match line.mask {
            Some((v, zero)) => {
                if self.variables[v].bank != Bank::Mask {
                    return Err(error(
                        ErrorKind::Mask,
                        "the write mask must be an `omr` register",
                    ));
                }

                let writes_it = matches!(
                    sem,
                    Sem::Vector(super::VOp::Gather(..) | super::VOp::Scatter(..))
                );

                self.touch(v, 8, writes_it, true);
                Some((at[v], zero))
            }
            None => None,
        };

        // `xchg reg, [mem]` and `xchg [mem], reg` are one instruction.
        if matches!(sem, Sem::Core(super::Op::Xchg))
            && let [first @ Source::Var(_), second @ Source::Mem(_)] = *sources
        {
            return self.emit(line, instruction, &[second, first], at);
        }

        let mut broadcast = false;
        let mut given = Vec::with_capacity(sources.len());

        for source in sources {
            given.push(match *source {
                Source::Var(v) => match (self.slots[v].context, self.context_register) {
                    (Some(offset), Some(base)) => Operand::Mem(Address {
                        base: Some(base),
                        index: None,
                        disp: i32::try_from(offset).unwrap_or(0),
                        rip: false,
                    }),
                    _ => self.register_operand(self.variables[v].bank, at[v]),
                },
                Source::Imm(value) => Operand::Imm(value),
                Source::Mem(memory) => {
                    broadcast |= memory.broadcast;
                    Operand::Mem(self.address(memory, at)?)
                }
            });
        }

        let explicit: Option<u16> = match line.suffix {
            Some("x") => Some(16),
            Some("y") => Some(32),
            Some("z") => Some(64),
            _ => None,
        };
        let candidates: Vec<u16> = if mmx_line {
            vec![8]
        } else if let Some(length) = explicit {
            vec![length]
        } else if matches!(sem, Sem::Vector(_)) {
            vec![self.config.length, 16, 32]
        } else {
            vec![16]
        };
        let size_candidates: Vec<u16> = match sem {
            // The instruction alone says how wide its memory operand is.
            Sem::Scalar(super::XOp::Hint | super::XOp::CmpxchgPair(_)) => vec![1, 8, 16, 4],
            Sem::Core(super::Op::Setcc(_)) => vec![1],
            Sem::Core(_) | Sem::Scalar(_) => {
                if given.is_empty() {
                    vec![size, 4]
                } else {
                    vec![size]
                }
            }
            Sem::Mask(..) => vec![4],
            Sem::Vector(_) => vec![size, 4, 8],
        };
        let chosen = candidates.iter().find_map(|&length| {
            size_candidates.iter().find_map(|&size| {
                select_in(
                    instruction,
                    &given,
                    size,
                    length,
                    mask,
                    broadcast,
                    line.round.is_some(),
                )
                .filter(|enc| {
                    extension.is_none_or(|(from, _)| source_bytes(sem, enc, size) == Some(from))
                })
                .map(|enc| (enc, size, length))
            })
        });
        let Some((enc, size, length)) = chosen else {
            // A legacy two-operand line on a VEX-only instruction: `dst, src` is `dst, dst, src`.
            if given.len() == 2 && !takes(instruction, 2) && takes(instruction, 3) {
                let doubled = [sources[0], sources[0], sources[1]];

                return self.emit(line, instruction, &doubled, at);
            }

            // `dst, a, b` on a two-operand instruction is `dst = a op b`: `a` is copied into
            // `dst` first.
            if !instruction.vex
                && matches!(sem, Sem::Vector(_))
                && !takes(instruction, given.len())
                && takes(instruction, given.len() - 1)
                && let [Source::Var(dst), Source::Var(from), ref rest @ ..] = *sources
                && self.variables[dst].bank == Bank::Vec
                && self.variables[from].bank == Bank::Vec
            {
                if dst != from {
                    if rest.contains(&Source::Var(dst)) {
                        return Err(helped(
                            ErrorKind::Operand,
                            format!("`{}` overwrites its second source", line.written),
                            "name a destination the second source is not in",
                        ));
                    }

                    let registers = vec![Operand::Vec(at[dst]), Operand::Vec(at[from])];

                    self.body.push(fixed("movdqa", registers, 4, 16)?);
                    self.touch(from, 16, false, true);
                    self.touch(dst, 16, true, true);
                }

                let mut shorter = vec![Source::Var(dst)];

                shorter.extend_from_slice(rest);

                return self.emit(line, instruction, &shorter, at);
            }

            return Err(self.no_form(line, instruction, &given, size, candidates[0]));
        };
        let shape = operands(sem, enc);
        let legacy = enc.space == Space::Legacy;

        if let Some(mode) = line.round {
            let scalar = lengths(sem, enc) == [16];
            let registers = !given.iter().any(|o| matches!(o, Operand::Mem(_)));
            let allowed = match rounds(sem, size) {
                Some(Rounds::Mode) => true,
                Some(Rounds::Suppress) => mode == 0,
                None => false,
            };

            if !allowed || !registers || !(length == 64 || scalar) {
                return Err(helped(
                    ErrorKind::Operand,
                    format!("`{}` takes no rounding mode here", line.written),
                    "a rounding mode is for a conversion between registers, 512 bits wide or scalar",
                ));
            }
        }

        for (position, (source, &arg)) in sources.iter().zip(&shape).enumerate() {
            match *source {
                Source::Var(v) => {
                    let width = argument_bytes(arg, size, length);
                    let written = writes(sem, position, sources.len());

                    self.touch(v, width, written, legacy);
                }
                Source::Mem(memory) => {
                    if let Some(base) = memory.base {
                        self.touch(base, 8, false, true);
                    }

                    if let Some((index, _)) = memory.index {
                        self.touch(index, length, false, true);
                    }
                }
                Source::Imm(_) => {}
            }
        }

        let accesses = sources.iter().any(|s| matches!(s, Source::Mem(_)))
            && !matches!(sem, Sem::Core(super::Op::Lea));

        self.memory |= accesses || super::plan::reaches_memory(sem);
        self.effects |= super::plan::has_effects(sem)
            || (accesses && matches!(given.first(), Some(Operand::Mem(_))));
        self.wide |= matches!(sem, Sem::Vector(_)) && length >= 32;
        self.mmx |= mmx_line || (matches!(sem, Sem::Vector(_)) && length == 8 && mmx(sem, enc));

        if let Sem::Scalar(super::XOp::Direction(down)) = sem {
            self.down = down;
        }

        self.body.push(Op {
            instruction,
            enc,
            operands: given,
            size,
            length,
            mask,
            broadcast,
            round: line.round,
        });
        Ok(())
    }

    /// A string compare names its index or mask register, its lengths when they are explicit,
    /// both strings and the control byte.
    fn check_string_compare(&self, line: &Line<'_>, sem: Sem) -> Result<(), Error> {
        let Sem::Vector(super::VOp::Pcmpstr(explicit_length, _)) = sem else {
            return Ok(());
        };
        let count = if explicit_length {
            6
        } else {
            4
        };

        if line.operands.len() != count {
            return Err(error(
                ErrorKind::Count,
                format!("`{}` takes {count} operands", line.written),
            ));
        }

        if !matches!(line.operands.last(), Some(Source::Imm(-128..=255))) {
            return Err(error(
                ErrorKind::Operand,
                format!("`{}` needs an 8-bit control constant", line.written),
            ));
        }

        Ok(())
    }

    fn no_form(
        &self,
        line: &Line<'_>,
        instruction: &Instruction,
        given: &[Operand],
        size: u16,
        length: u16,
    ) -> Error {
        let kinds: Vec<&str> = given
            .iter()
            .map(|o| match o {
                Operand::Gpr(_) => "gpr",
                Operand::Vec(_) => "vec",
                Operand::Mask(_) => "omr",
                Operand::Mem(_) => "mem",
                Operand::Imm(_) => "imm",
            })
            .collect();
        let forms = instruction.forms().join("`, `");
        let counted = instruction
            .encodings()
            .any(|enc| operands(instruction.sem(), enc).len() == given.len());

        let zeroed: Vec<Operand> = given
            .iter()
            .map(|&o| match o {
                Operand::Imm(_) => Operand::Imm(0),
                o => o,
            })
            .collect();
        let immediate = given.iter().find_map(|&o| match o {
            Operand::Imm(value) => Some(value),
            _ => None,
        });

        if let Some(value) = immediate
            && select(instruction, &zeroed, size, length, None, false).is_some()
        {
            return helped(
                ErrorKind::Immediate,
                format!("immediate {value} does not fit in this `{}`", line.written),
                "an immediate has at most 32 bits, sign-extended, except in `mov.q`; use a wider size suffix or a variable",
            );
        }

        if matches!(instruction.sem(), Sem::Mask(..))
            && given
                .iter()
                .any(|o| matches!(o, Operand::Gpr(_) | Operand::Vec(_)))
            && counted
        {
            return helped(
                ErrorKind::Mask,
                format!("`{}` needs mask register operands", line.written),
                "declare mask registers with the `omr` class, as in `k1: omr;`",
            );
        }

        if !counted {
            return helped(
                ErrorKind::Count,
                format!(
                    "`{}` does not take {} operand{}",
                    line.written,
                    line.operands.len(),
                    if line.operands.len() == 1 {
                        ""
                    } else {
                        "s"
                    }
                ),
                format!("it is written `{forms}`"),
            );
        }

        helped(
            ErrorKind::Form,
            format!(
                "no form of `{}` takes ({}) at this size",
                line.written,
                kinds.join(", ")
            ),
            format!("it is written `{forms}`"),
        )
    }

    fn address(&self, memory: MemoryRef, at: &[u8]) -> Result<Address, Error> {
        let register = |v: usize, vector: bool| {
            let bank = self.variables[v].bank;

            if bank == Bank::Gpr || vector && bank == Bank::Vec {
                Ok(at[v])
            } else {
                Err(error(
                    ErrorKind::Operand,
                    "an address is made of general-purpose registers",
                ))
            }
        };
        let base = memory.base.map(|v| register(v, false)).transpose()?;
        let index = match memory.index {
            Some((v, scale)) => Some((register(v, true)?, scale)),
            None => None,
        };

        Ok(Address {
            base,
            index,
            disp: memory.disp,
            rip: false,
        })
    }

    /// Appends an exchange of two registers of a bank.
    fn exchange(&mut self, bank: Bank, a: u8, b: u8) -> Result<(), Error> {
        let op = |name: &str, x: u8, y: u8, size: u16, length: u16| {
            let operands = if bank == Bank::Gpr {
                vec![Operand::Gpr(x), Operand::Gpr(y)]
            } else {
                vec![Operand::Vec(x), Operand::Vec(y)]
            };

            fixed(name, operands, size, length)
        };

        if bank == Bank::Gpr {
            self.body.push(op("xchg", a, b, 8, 16)?);
        } else {
            // Three exclusive ors exchange two vector registers.
            for (x, y) in [(a, b), (b, a), (a, b)] {
                self.body.push(op("pxor", x, y, 4, 16)?);
            }
        }

        Ok(())
    }

    fn finish(mut self, last: usize) -> Result<Block, Error> {
        let at_last = |e: Error| Error {
            line: last,
            ..e
        };

        // The calling convention wants the direction flag clear.
        if self.down {
            self.body
                .push(fixed("cld", vec![], 4, 16).map_err(at_last)?);
        }

        let mut context_size = self.spilled;

        for slot in &mut self.slots {
            if slot.width == 0 {
                slot.width = if slot.bank == Bank::Vec {
                    16
                } else {
                    8
                };
            }

            // A backend can name only the sixteen registers every x86-64 processor has.
            if slot.bank != Bank::Gpr
                && (slot.width > 16 || slot.register > 15 || slot.bank != Bank::Vec)
            {
                slot.context = Some(context_size);
                context_size += 64;
            }
        }

        let mut context_register = self.context_register;

        if context_size != 0 && context_register.is_none() {
            let used = self
                .slots
                .iter()
                .filter(|s| s.bank == Bank::Gpr)
                .fold(self.demanded[0], |mask, s| mask | 1 << s.register);
            let Some(free) = GPR_ORDER.iter().copied().find(|&r| used >> r & 1 == 0) else {
                return Err(at_last(error(
                    ErrorKind::Registers,
                    "this block uses more registers than the processor has",
                )));
            };

            context_register = Some(free);
        }

        // A block that exchanges registers passes through ones no variable holds (`rbx`), so
        // every register of it stays where it is.
        let exchanges = self.exchanged != [0; 2];

        for (slot, variable) in self.slots.iter_mut().zip(self.variables) {
            let vector = usize::from(slot.bank == Bank::Vec);
            let cared = self.demanded[vector];

            slot.free = !exchanges
                && matches!(slot.bank, Bank::Gpr | Bank::Vec)
                && slot.context.is_none()
                && variable.pin.is_none()
                && cared >> slot.register & 1 == 0;
        }

        let mut prologue = Vec::new();
        let mut epilogue = Vec::new();

        for slot in &self.slots {
            let (Some(offset), Some(base)) = (slot.context, context_register) else {
                continue;
            };

            // A general-purpose input is read where the block names it.
            if slot.bank == Bank::Gpr {
                continue;
            }

            let memory = Operand::Mem(Address {
                base: Some(base),
                index: None,
                disp: i32::try_from(offset).unwrap_or(0),
                rip: false,
            });
            let (name, register, size, length) = match slot.bank {
                Bank::Mask => ("kmovq", Operand::Mask(slot.register), 4, 16),
                Bank::Mmx => ("movq", Operand::Vec(slot.register), 8, 8),
                _ => (
                    if slot.width > 32 || slot.register > 15 {
                        "vmovdqu64"
                    } else {
                        "vmovdqu"
                    },
                    Operand::Vec(slot.register),
                    4,
                    slot.width,
                ),
            };

            prologue.push(fixed(name, vec![register, memory], size, length).map_err(at_last)?);

            if slot.written {
                epilogue.push(fixed(name, vec![memory, register], size, length).map_err(at_last)?);
            }
        }

        if self.mmx {
            epilogue.push(fixed("emms", vec![], 4, 16).map_err(at_last)?);
        }

        Ok(Block {
            slots: self.slots,
            body: self.body,
            prologue,
            epilogue,
            context_register,
            context_size,
            memory: self.memory,
            effects: self.effects,
            wide: self.wide,
            mmx: self.mmx,
        })
    }
}

/// The operands of a line that need a copy of their variable first: an implicit input that
/// is also an implicit output of another register, as in `xgetbv i, lo, i`.
#[must_use]
pub fn copied_inputs(line: &Line<'_>) -> Vec<usize> {
    let demanded = demands(line);
    let variable = |position: usize| line.operands.get(position);

    demanded
        .iter()
        .filter(|input| {
            !input.written
                && demanded.iter().any(|other| {
                    other.position != input.position
                        && other.register != input.register
                        && variable(other.position) == variable(input.position)
                })
        })
        .map(|input| input.position)
        .collect()
}

/// Whether some encoding of `instruction` is written with `count` operands.
fn takes(instruction: &Instruction, count: usize) -> bool {
    instruction
        .encodings()
        .any(|enc| operands(instruction.sem(), enc).len() == count)
}

/// The instruction a mnemonic means in a block: the VEX spelling in an AVX one.
fn spelled(instruction: &'static Instruction, vex: bool) -> &'static Instruction {
    if vex && !instruction.vex && matches!(instruction.sem(), Sem::Vector(_)) {
        named(&format!("v{}", instruction.name)).unwrap_or(instruction)
    } else {
        instruction
    }
}

/// The kind of register a `name:` declares as operand `position` of a line, from the kinds
/// of the other operands where those are known.
#[must_use]
pub fn declared_bank(
    instruction: &'static Instruction,
    config: Config,
    position: usize,
    known: &[Option<Bank>],
    length: u16,
) -> Bank {
    let instruction = spelled(instruction, config.vex);
    let sem = instruction.sem();
    let bank = |arg: Arg| match arg {
        Arg::Reg(class, _) | Arg::RegMem(class, ..) => Some(match class {
            super::Class::Gpr => Bank::Gpr,
            super::Class::Vec => Bank::Vec,
            super::Class::Mask => Bank::Mask,
        }),
        _ => None,
    };
    let matching = |evex: bool| {
        instruction
            .encodings()
            .filter(|enc| (enc.space == Space::Evex) == evex)
            .map(|enc| operands(sem, enc))
            .filter(|shape| shape.len() == known.len())
            .find(|shape| {
                shape.iter().zip(known).all(|(&arg, &have)| {
                    have.is_none() || bank(arg).is_none_or(|b| Some(b) == have)
                })
            })
            .and_then(|shape| bank(shape[position]))
    };

    // `kmov x:, k` reads a mask into a general-purpose register; the other forms give `(k, k)`
    // too, which a name must not take.
    if matches!(sem, Sem::Mask(..))
        && position == 0
        && known.get(1) == Some(&Some(Bank::Mask))
        && instruction.name.starts_with("kmov")
    {
        return Bank::Gpr;
    }

    // Only the EVEX form of a 512-bit compare writes a mask register.
    let wide = length == 64;

    matching(wide)
        .or_else(|| matching(!wide))
        // A spelling with more or fewer operands than the encodings have: a three-operand
        // line of a two-operand instruction, or a line that names implicit registers.
        .unwrap_or(match sem {
            // The index (or the `xmm0` mask) and the explicit lengths come before the strings.
            Sem::Vector(super::VOp::Pcmpstr(_, to_mask))
                if position + 3 < known.len() && !(to_mask && position == 0) =>
            {
                Bank::Gpr
            }
            Sem::Vector(_) => Bank::Vec,
            _ => Bank::Gpr,
        })
}

/// An instruction the block itself adds.
fn fixed(name: &str, operands: Vec<Operand>, size: u16, length: u16) -> Result<Op, Error> {
    let found = named(name).and_then(|instruction| {
        select(instruction, &operands, size, length, None, false).map(|enc| (instruction, enc))
    });
    let Some((instruction, enc)) = found else {
        return Err(error(
            ErrorKind::Form,
            format!("`{name}` cannot take these registers"),
        ));
    };

    Ok(Op {
        instruction,
        enc,
        operands,
        size,
        length,
        mask: None,
        broadcast: false,
        round: None,
    })
}

/// Adds what a short form leaves out: a shift's count of one, and `imul`'s first source.
fn complete(sem: Sem, sources: &mut Vec<Source>) {
    use super::{Op, XOp};

    match sem {
        Sem::Core(Op::Shift(_)) | Sem::Scalar(XOp::RotateCarry(_)) if sources.len() == 1 => {
            sources.push(Source::Imm(1));
        }
        Sem::Core(Op::Imul) if sources.len() == 2 && matches!(sources[1], Source::Imm(_)) => {
            sources.insert(1, sources[0]);
        }
        // `pclmulhqlqdq` and its family say the immediate in their name.
        Sem::Vector(super::VOp::Pclmul(Some(selector))) => {
            sources.push(Source::Imm(i64::from(selector)));
        }
        _ => {}
    }
}

/// What a rounding mode on an instruction does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rounds {
    /// `!n`, `!d`, `!u` and `!z`: the result is rounded that way.
    Mode,
    /// `!` alone: the result does not depend on the mode.
    Suppress,
}

/// What rounding an instruction takes at this operand size: `None` where it takes none, as a
/// widening conversion from integers, which is exact.
#[must_use]
pub fn rounds(sem: Sem, size: u16) -> Option<Rounds> {
    use super::{Conv, Cvt, Ty, VOp};

    let Sem::Vector(op) = sem else {
        return None;
    };

    Some(match op {
        VOp::CvtDq(Cvt::FloatToIntTrunc)
        | VOp::Cvt(
            Conv::FloatToInt(_, _, true, _)
            | Conv::ScalarToGpr(_, true, _)
            | Conv::FloatToFloat(Ty::F32, Ty::F64)
            | Conv::ScalarFloat(Ty::F32, Ty::F64),
        ) => Rounds::Suppress,
        VOp::Cvt(Conv::IntToFloat(Ty::I32, Ty::F64, _)) => return None,
        VOp::Cvt(Conv::GprToScalar(Ty::F64, _)) if size < 8 => return None,
        VOp::CvtDq(_) | VOp::Cvt(_) => Rounds::Mode,
        _ => return None,
    })
}

/// How assembly text writes rounding `mode` ([`super::Insn::round`]) for an instruction.
#[must_use]
pub fn round_decoration(sem: Sem, mode: u8) -> &'static str {
    match (rounds(sem, 8), mode) {
        (Some(Rounds::Suppress), _) => "{sae}",
        (_, 1) => "{rd-sae}",
        (_, 2) => "{ru-sae}",
        (_, 3) => "{rz-sae}",
        _ => "{rn-sae}",
    }
}

/// The bytes of the register or memory source of `movzx` or `movsx`.
fn source_bytes(sem: Sem, enc: &super::Enc, size: u16) -> Option<u16> {
    operands(sem, enc)
        .get(1)
        .map(|&arg| argument_bytes(arg, size, 16))
}

fn argument_bytes(arg: Arg, size: u16, length: u16) -> u16 {
    let of = |w: Width| w.bytes(size, length);

    match arg {
        Arg::Reg(_, w) | Arg::RegMem(_, w, _) | Arg::Mem(w) => of(w),
        _ => 8,
    }
}
