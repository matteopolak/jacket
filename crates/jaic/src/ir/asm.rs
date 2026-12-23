//! The `#asm` block an [`Inst::Asm`](super::Inst::Asm) runs.
use std::sync::Arc;

use jaic_asm::a64::block as a64;
use jaic_codec::{Codec, Decode, Encode, Reader};
/// An operand of an [`AsmLine`].
pub use jaic_isa::x64::block::Source;
use jaic_isa::x64::block::{Bank, Block, Config, Error, Line, MemoryRef, Variable, build};
use jaic_isa::x64::named;

use super::Val;

/// One instruction line, by name.
#[derive(Clone, Debug)]
pub struct AsmLine {
    /// The instruction's name in the table, without a size suffix.
    pub name: String,
    /// The mnemonic as written, which for `movzx` and `movsx` names the sizes.
    pub written: String,
    pub suffix: Option<String>,
    pub dynamic: Option<u16>,
    pub operands: Vec<Source>,
    pub mask: Option<(usize, bool)>,
    /// The embedded rounding mode (`jaic_isa::x64::Insn::round`).
    pub round: Option<u8>,
    /// An arm64 condition written last.
    pub condition: Option<u8>,
    /// An arm64 shift written last: kind and amount.
    pub shift: Option<(u8, u8)>,
}

/// A block as it was written, over variables.
#[derive(Clone, Debug)]
pub struct AsmSource {
    /// `#asm ARM64`: the lines are arm64's.
    pub arm: bool,
    pub vex: bool,
    /// The vector length in bytes of a line without a size.
    pub length: u16,
    pub variables: Vec<Variable>,
    pub lines: Vec<AsmLine>,
}

/// A block and the instructions built from it.
pub struct AsmBlock {
    pub source: AsmSource,
    pub built: Built,
}

/// The instructions of a block, for the processor it is written for.
pub enum Built {
    X64(Block),
    A64(a64::Block),
}

impl Built {
    /// Whether the block writes variable `v`.
    #[must_use]
    pub fn writes(&self, v: usize) -> bool {
        match self {
            Built::X64(block) => block.slots[v].written,
            Built::A64(block) => block.slots[v].written,
        }
    }
}

impl AsmSource {
    /// Whether every variable a line names is one of `variables`, as it is for a block that was
    /// checked. One read from a damaged file may name others.
    fn names_its_variables(&self) -> bool {
        self.lines.iter().all(|line| {
            let named = line.operands.iter().flat_map(|&operand| match operand {
                Source::Var(v) => [Some(v), None],
                Source::Imm(_) => [None, None],
                Source::Mem(m) => [m.base, m.index.map(|(v, _)| v)],
            });
            let mask = line.mask.map(|(v, _)| v);

            named
                .chain([mask])
                .flatten()
                .all(|v| v < self.variables.len())
        })
    }
}

impl AsmBlock {
    /// Assigns the block its registers.
    ///
    /// # Errors
    /// The first line no processor could run as written. A name the table does not have is
    /// the caller's to report.
    pub fn new(source: AsmSource) -> Result<AsmBlock, Error> {
        let built = if source.arm {
            let lines: Vec<a64::Line<'_>> = source
                .lines
                .iter()
                .map(|line| a64::Line {
                    name: &line.name,
                    suffix: line.suffix.as_deref(),
                    operands: &line.operands,
                    condition: line.condition,
                    shift: line.shift,
                })
                .collect();

            Built::A64(a64::build(&source.variables, &lines)?)
        } else {
            let lines: Vec<Line<'_>> = source
                .lines
                .iter()
                .filter_map(|line| {
                    Some(Line {
                        instruction: named(&line.name)?,
                        written: &line.written,
                        suffix: line.suffix.as_deref(),
                        dynamic: line.dynamic,
                        operands: line.operands.clone(),
                        mask: line.mask,
                        round: line.round,
                    })
                })
                .collect();
            let config = Config {
                vex: source.vex,
                length: source.length,
            };

            Built::X64(build(config, &source.variables, &lines)?)
        };

        Ok(AsmBlock {
            source,
            built,
        })
    }
}

impl std::fmt::Debug for AsmBlock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.source.fmt(f)
    }
}

/// Runs a block over the variables at `args`, one for each, and writes them back.
#[derive(Clone, Debug, jaic_codec::Codec)]
pub struct AsmInst {
    pub block: Arc<AsmBlock>,
    /// The address of each variable's storage.
    pub args: Vec<Val>,
}

impl std::hash::Hash for AsmInst {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        let mut bytes = Vec::new();

        self.block.source.encode(&mut bytes);
        bytes.hash(state);
        self.args.hash(state);
    }
}

#[derive(Codec)]
enum StoredSource {
    Var(usize),
    Imm(i64),
    Mem {
        base: Option<usize>,
        index: Option<(usize, u8)>,
        disp: i32,
        broadcast: bool,
    },
}

impl From<Source> for StoredSource {
    fn from(source: Source) -> StoredSource {
        match source {
            Source::Var(v) => StoredSource::Var(v),
            Source::Imm(v) => StoredSource::Imm(v),
            Source::Mem(m) => StoredSource::Mem {
                base: m.base,
                index: m.index,
                disp: m.disp,
                broadcast: m.broadcast,
            },
        }
    }
}

impl From<StoredSource> for Source {
    fn from(source: StoredSource) -> Source {
        match source {
            StoredSource::Var(v) => Source::Var(v),
            StoredSource::Imm(v) => Source::Imm(v),
            StoredSource::Mem {
                base,
                index,
                disp,
                broadcast,
            } => Source::Mem(MemoryRef {
                base,
                index,
                disp,
                broadcast,
            }),
        }
    }
}

impl Encode for AsmSource {
    fn encode(&self, out: &mut Vec<u8>) {
        self.arm.encode(out);
        self.vex.encode(out);
        self.length.encode(out);
        self.variables.len().encode(out);

        for v in &self.variables {
            (v.bank as u8).encode(out);
            v.bytes.encode(out);
            v.signed.encode(out);
            v.natural.encode(out);
            v.pin.encode(out);
        }

        self.lines.len().encode(out);

        for line in &self.lines {
            line.name.encode(out);
            line.written.encode(out);
            line.suffix.encode(out);
            line.dynamic.encode(out);
            line.operands
                .iter()
                .map(|&o| StoredSource::from(o))
                .collect::<Vec<_>>()
                .encode(out);
            line.mask.encode(out);
            line.round.encode(out);
            line.condition.encode(out);
            line.shift.encode(out);
        }
    }
}

impl Decode for AsmSource {
    fn decode(input: &mut Reader<'_>) -> Option<Self> {
        let arm = bool::decode(input)?;
        let vex = bool::decode(input)?;
        let length = u16::decode(input)?;
        let mut variables = Vec::new();

        for _ in 0..usize::decode(input)? {
            let bank = match u8::decode(input)? {
                0 => Bank::Gpr,
                1 => Bank::Vec,
                2 => Bank::Mmx,
                3 => Bank::Mask,
                _ => return None,
            };

            variables.push(Variable {
                bank,
                bytes: u16::decode(input)?,
                signed: bool::decode(input)?,
                natural: bool::decode(input)?,
                pin: Option::decode(input)?,
            });
        }

        let mut lines = Vec::new();

        for _ in 0..usize::decode(input)? {
            lines.push(AsmLine {
                name: String::decode(input)?,
                written: String::decode(input)?,
                suffix: Option::decode(input)?,
                dynamic: Option::decode(input)?,
                operands: Vec::<StoredSource>::decode(input)?
                    .into_iter()
                    .map(Source::from)
                    .collect(),
                mask: Option::decode(input)?,
                round: Option::decode(input)?,
                condition: Option::decode(input)?,
                shift: Option::decode(input)?,
            });
        }

        Some(AsmSource {
            arm,
            vex,
            length,
            variables,
            lines,
        })
    }
}

impl Encode for AsmBlock {
    fn encode(&self, out: &mut Vec<u8>) {
        self.source.encode(out);
    }
}

impl Decode for AsmBlock {
    fn decode(input: &mut Reader<'_>) -> Option<Self> {
        let source = AsmSource::decode(input)?;

        if !source.names_its_variables() {
            return None;
        }

        AsmBlock::new(source).ok()
    }
}
