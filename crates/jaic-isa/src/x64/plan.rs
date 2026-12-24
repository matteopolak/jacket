//! What a block needs to know of each instruction beyond its encoding: the registers it
//! demands, the operands it writes and what it does besides.
use super::block::{Bank, Error, ErrorKind, Line, Source};
use super::{BitTest, KOp, Op, Rep, Sem, ShaOp, StrOp, VOp, XOp};

/// An operand that must be in a particular register.
#[derive(Clone, Copy, Debug)]
pub(super) struct Demand {
    /// The operand's position as written.
    pub position: usize,
    pub bank: Bank,
    pub register: u8,
    pub written: bool,
    /// The encoding does not name it: it is not an operand of the instruction's bytes.
    pub implicit: bool,
}

const RAX: u8 = 0;
const RCX: u8 = 1;
const RDX: u8 = 2;
const RBX: u8 = 3;
const RSI: u8 = 6;
const RDI: u8 = 7;
const R11: u8 = 11;
/// Where the Linux system call takes its arguments: `rdi`, `rsi`, `rdx`, `r10`, `r8` and `r9`.
pub(super) const SYSCALL_ARGUMENTS: [u8; 6] = [7, 6, 2, 10, 8, 9];

fn implicit(position: usize, register: u8, written: bool) -> Demand {
    Demand {
        position,
        bank: Bank::Gpr,
        register,
        written,
        implicit: true,
    }
}

/// A count the encoding names as `cl`, written as a variable.
fn count(line: &Line<'_>, position: usize) -> Vec<Demand> {
    if matches!(line.operands.get(position), Some(Source::Var(_))) {
        vec![Demand {
            implicit: false,
            ..implicit(position, RCX, false)
        }]
    } else {
        Vec::new()
    }
}

fn xmm0(position: usize, written: bool) -> Demand {
    Demand {
        bank: Bank::Vec,
        ..implicit(position, 0, written)
    }
}

/// The operands of `line` that go in particular registers.
pub(super) fn demands(line: &Line<'_>) -> Vec<Demand> {
    let n = line.operands.len();
    let immediate_last = matches!(line.operands.last(), Some(Source::Imm(_)));

    match line.instruction.sem() {
        Sem::Core(op) => match op {
            Op::Mul | Op::Imul if n == 3 && !immediate_last => {
                vec![implicit(0, RDX, true), implicit(1, RAX, true)]
            }
            Op::Cmpxchg if n == 3 => vec![implicit(2, RAX, true)],
            Op::Cpuid if n == 4 => vec![
                implicit(0, RAX, true),
                implicit(1, RBX, true),
                implicit(2, RCX, true),
                implicit(3, RDX, true),
            ],
            Op::Rdtsc if n == 2 => vec![implicit(0, RDX, true), implicit(1, RAX, true)],
            Op::Rdtscp if n == 3 => vec![
                implicit(0, RDX, true),
                implicit(1, RAX, true),
                implicit(2, RCX, true),
            ],
            // The arguments are not placed by position: each is pinned to its register.
            Op::Syscall if n >= 3 => vec![
                implicit(0, RCX, true),
                implicit(1, R11, true),
                implicit(2, RAX, true),
            ],
            Op::Shift(_) => count(line, 1),
            _ => Vec::new(),
        },
        Sem::Scalar(op) => scalar(line, op),
        Sem::Mask(..) => Vec::new(),
        Sem::Vector(op) => match op {
            // The legacy blends take their selector in `xmm0`.
            VOp::BlendVar(_) if n == 3 && !line.instruction.vex => vec![xmm0(2, false)],
            VOp::Sha(ShaOp::Sha256Rnds2) if n == 3 => vec![xmm0(2, false)],
            VOp::Pcmpstr(explicit_length, to_mask) => {
                let mut out = vec![if to_mask {
                    xmm0(0, true)
                } else {
                    implicit(0, RCX, true)
                }];

                if explicit_length {
                    out.push(implicit(1, RAX, false));
                    out.push(implicit(2, RDX, false));
                }

                out
            }
            _ => Vec::new(),
        },
    }
}

fn scalar(line: &Line<'_>, op: XOp) -> Vec<Demand> {
    let n = line.operands.len();

    match op {
        XOp::Div(_) if n == 3 => vec![implicit(0, RDX, true), implicit(1, RAX, true)],
        XOp::Div(_) if n == 2 => vec![implicit(0, RAX, true)],
        XOp::WidenA(_) => vec![implicit(0, RAX, true)],
        XOp::SignFill(_) => vec![implicit(0, RDX, true), implicit(1, RAX, false)],
        XOp::DoubleShift(_) => count(line, 2),
        XOp::RotateCarry(_) => count(line, 1),
        XOp::Mulx if n == 4 => vec![implicit(3, RDX, false)],
        XOp::CmpxchgPair(_) if n == 5 => vec![
            implicit(0, RDX, true),
            implicit(1, RAX, true),
            implicit(3, RCX, false),
            implicit(4, RBX, false),
        ],
        XOp::Lahf | XOp::Sahf => vec![implicit(0, RAX, true)],
        XOp::Xlat => vec![implicit(0, RBX, false), implicit(1, RAX, true)],
        XOp::Xgetbv => vec![
            implicit(0, RDX, true),
            implicit(1, RAX, true),
            implicit(2, RCX, false),
        ],
        XOp::Str(string, repeat) => {
            let (first, second) = match string {
                StrOp::Movs | StrOp::Cmps => ((RDI, true), (RSI, true)),
                StrOp::Stos | StrOp::Scas => ((RDI, true), (RAX, false)),
                StrOp::Lods => ((RAX, true), (RSI, true)),
            };
            let mut out = vec![
                implicit(0, first.0, first.1),
                implicit(1, second.0, second.1),
            ];

            if repeat != Rep::Once {
                out.push(implicit(2, RCX, true));
            }

            out
        }
        _ => Vec::new(),
    }
}

/// Whether the instruction writes the operand at `position` of the `count` it names.
pub(super) fn writes(sem: Sem, position: usize, count: usize) -> bool {
    match sem {
        Sem::Core(op) => match op {
            Op::Alu(super::Alu::Cmp | super::Alu::Test) | Op::Bt(BitTest::Bt) | Op::Mul => false,
            Op::Imul if count == 1 => false,
            Op::Xchg | Op::Xadd => position < 2,
            _ => position == 0,
        },
        Sem::Scalar(op) => match op {
            XOp::Div(_) | XOp::Hint | XOp::Ldmxcsr | XOp::Int => false,
            XOp::Mulx => position < 2,
            _ => position == 0,
        },
        Sem::Mask(op, _) => !matches!(op, KOp::OrTest | KOp::Test) && position == 0,
        Sem::Vector(op) => match op {
            VOp::Comis(_) | VOp::Ptest | VOp::Pcmpstr(..) => false,
            // A VEX gather clears its mask register.
            VOp::Gather(..) => position == 0 || position == 2,
            _ => position == 0,
        },
    }
}

/// Whether the instruction reaches memory no operand names.
pub(super) fn reaches_memory(sem: Sem) -> bool {
    matches!(
        sem,
        Sem::Core(Op::Syscall | Op::Fence(_))
            | Sem::Scalar(XOp::Str(..) | XOp::Xlat | XOp::Int | XOp::Ldmxcsr)
    )
}

/// Whether the instruction must run though nothing uses its results (`div` may fault).
pub(super) fn has_effects(sem: Sem) -> bool {
    matches!(
        sem,
        Sem::Core(
            Op::Syscall
                | Op::Fence(_)
                | Op::Pause
                | Op::Int3
                | Op::Rdtsc
                | Op::Rdtscp
                | Op::Rdrand
                | Op::Rdseed
                | Op::Cpuid
        ) | Sem::Scalar(
            XOp::Str(..)
                | XOp::Hint
                | XOp::Int
                | XOp::Xgetbv
                | XOp::Rdpid
                | XOp::Ldmxcsr
                | XOp::CmpxchgPair(_)
                | XOp::Div(_)
        )
    )
}

/// The source and destination sizes `movzxbq` and the like name.
pub(super) fn extension_sizes(sem: Sem, written: &str) -> Result<Option<(u16, u16)>, Error> {
    if !matches!(sem, Sem::Core(Op::Movzx | Op::Movsx)) {
        return Ok(None);
    }

    let letters = written
        .strip_prefix("movzx")
        .or_else(|| written.strip_prefix("movsx"))
        .unwrap_or("");
    let size = |c: char| match c {
        'b' => Some(1),
        'w' => Some(2),
        'd' => Some(4),
        'q' => Some(8),
        _ => None,
    };
    let chars: Vec<char> = letters.chars().collect();
    let sizes = match chars.as_slice() {
        [] if written == "movsxd" => Some((4, 8)),
        [from, to] => size(*from).zip(size(*to)).filter(|(from, to)| from < to),
        _ => None,
    };

    sizes.map(Some).ok_or_else(|| Error {
        line: 0,
        kind: ErrorKind::Operand,
        message: format!("`{written}` needs a source size and a larger destination size"),
        help: Some(
            "write them after the mnemonic, as in `movzxbw` (byte to word) or `movsxwq` (word to quadword)"
                .to_owned(),
        ),
    })
}
