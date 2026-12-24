//! Random operands that fit each layout of the arm64 table.
use jaic_isa::a64::{Enc, Instruction, Layout, Memory, Operand, Sem, Size};

/// xorshift64*.
pub(crate) struct Rng(pub(crate) u64);

impl Rng {
    pub(crate) fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    pub(crate) fn below(&mut self, n: u64) -> u64 {
        (self.next() >> 11) % n
    }

    fn number(&mut self, from: i64, to: i64) -> i64 {
        from + i64::try_from(self.below(u64::try_from(to - from).unwrap())).unwrap()
    }

    /// A register a variable can be in: not 31, and not the platform's `x18`.
    pub(crate) fn register(&mut self) -> u8 {
        loop {
            let r = u8::try_from(self.below(31)).unwrap();

            if r != 18 {
                return r;
            }
        }
    }

    fn vector(&mut self) -> u8 {
        u8::try_from(self.below(32)).unwrap()
    }
}

/// The bytes a load or store of this case moves.
pub(crate) fn access_bytes(instruction: &Instruction, size: Size) -> usize {
    match instruction.sem {
        Sem::Load(bytes, _) | Sem::Store(bytes) if bytes != 0 => usize::from(bytes),
        _ => size.element(),
    }
}

/// Operands for one case. `round` 0 takes the smallest choices, so optional ones are left out.
pub(crate) fn case(
    rng: &mut Rng,
    instruction: &'static Instruction,
    enc: &Enc,
    size: Size,
    round: usize,
) -> Vec<Operand> {
    use Operand::{Cond, Gpr, Imm, Mem, Shift, Vec as V};

    let vector = !matches!(size, Size::X | Size::W);
    let width = i64::try_from(size.element() * 8).unwrap();
    let data = |rng: &mut Rng| {
        if vector {
            V(rng.vector())
        } else {
            Gpr(rng.register())
        }
    };
    let cond = |rng: &mut Rng| Cond(u8::try_from(rng.below(14)).unwrap());
    let memory = |rng: &mut Rng, offset: i64| {
        Mem(Memory {
            base: rng.register(),
            index: None,
            offset: i32::try_from(offset).unwrap(),
        })
    };
    let scale = i64::try_from(access_bytes(instruction, size)).unwrap();

    match enc.layout {
        Layout::R1 => vec![Gpr(rng.register())],
        Layout::R2 => vec![Gpr(rng.register()), Gpr(rng.register())],
        Layout::R3 => vec![
            Gpr(rng.register()),
            Gpr(rng.register()),
            Gpr(rng.register()),
        ],
        Layout::R4 => (0..4).map(|_| Gpr(rng.register())).collect(),
        Layout::Shifted => {
            let rotates = matches!(instruction.sem, Sem::Logic(..));
            let kind = u8::try_from(rng.below(if rotates {
                4
            } else {
                3
            }))
            .unwrap();
            let by = if round == 0 {
                0
            } else {
                u8::try_from(rng.number(1, width)).unwrap()
            };
            let kind = if round == 0 {
                0
            } else {
                kind
            };
            let mut out: Vec<_> = (0..3).map(|_| Gpr(rng.register())).collect();

            out.push(Shift(kind, by));
            out
        }
        Layout::Imm12 => {
            let part = rng.number(1, 4096);
            let value = if round.is_multiple_of(2) {
                part
            } else {
                part << 12
            };

            vec![Gpr(rng.register()), Gpr(rng.register()), Imm(value)]
        }
        Layout::LogicImm => {
            // A run of ones, rotated, repeated.
            let block = 2u32
                << rng.below(if size == Size::X {
                    6
                } else {
                    5
                });
            let ones = u32::try_from(rng.number(1, i64::from(block))).unwrap();
            let mut pattern = u64::MAX >> (64 - ones);
            let by = u32::try_from(rng.below(u64::from(block))).unwrap();
            let mask = u64::MAX >> (64 - block);

            if by != 0 {
                pattern = (pattern >> by | pattern << (block - by)) & mask;
            }

            let mut at = block;

            while at < 64 {
                pattern |= pattern << at;
                at *= 2;
            }

            if size == Size::W {
                pattern &= 0xffff_ffff;
            }

            vec![
                Gpr(rng.register()),
                Gpr(rng.register()),
                Imm(pattern.cast_signed()),
            ]
        }
        Layout::MoveWide => {
            let mut out = vec![Gpr(rng.register()), Imm(rng.number(0, 0x1_0000))];

            if round % 2 == 1 {
                let by = rng.number(1, width / 16) * 16;

                out.push(Shift(0, u8::try_from(by).unwrap()));
            }

            out
        }
        Layout::Bitfield => vec![
            Gpr(rng.register()),
            Gpr(rng.register()),
            Imm(rng.number(0, width)),
            Imm(rng.number(0, width)),
        ],
        Layout::Extr => vec![
            Gpr(rng.register()),
            Gpr(rng.register()),
            Gpr(rng.register()),
            Imm(rng.number(0, width)),
        ],
        Layout::CondCmpReg | Layout::CondCmpImm => {
            let second = if enc.layout == Layout::CondCmpReg {
                Gpr(rng.register())
            } else {
                Imm(rng.number(0, 32))
            };

            vec![
                Gpr(rng.register()),
                second,
                Imm(rng.number(0, 16)),
                cond(rng),
            ]
        }
        Layout::CondSel => vec![
            Gpr(rng.register()),
            Gpr(rng.register()),
            Gpr(rng.register()),
            cond(rng),
        ],
        Layout::None => Vec::new(),
        Layout::Barrier => {
            let options = [1, 2, 3, 5, 6, 7, 9, 10, 11, 13, 14, 15];
            vec![Imm(options[usize::try_from(rng.below(12)).unwrap()])]
        }
        Layout::MemScaled => {
            let offset = if round == 0 {
                0
            } else {
                rng.number(0, 64) * scale
            };
            vec![data(rng), memory(rng, offset)]
        }
        Layout::MemUnscaled => {
            // An offset a scaled encoding cannot take, or the assembler would take that one.
            let offset = if scale == 1 {
                -rng.number(1, 257)
            } else {
                -rng.number(1, 256 / scale) * scale
            };
            vec![data(rng), memory(rng, offset)]
        }
        Layout::MemRegister => {
            let shift = if round.is_multiple_of(2) {
                0
            } else {
                u8::try_from(scale.trailing_zeros()).unwrap()
            };
            let base = rng.register();
            let index = loop {
                let r = rng.register();

                if r != base {
                    break r;
                }
            };

            vec![
                data(rng),
                Mem(Memory {
                    base,
                    index: Some((index, shift)),
                    offset: 0,
                }),
            ]
        }
        Layout::Pair => {
            let scale = if instruction.sem == Sem::LoadPair(true) {
                4
            } else {
                i64::try_from(size.element()).unwrap()
            };
            // Loading one register twice is not allowed.
            let first = data(rng);
            let second = loop {
                let other = data(rng);

                if other != first {
                    break other;
                }
            };
            let offset = rng.number(-64, 64) * scale;

            vec![first, second, memory(rng, offset)]
        }
        Layout::MemBase => vec![Gpr(rng.register()), memory(rng, 0)],
        Layout::Atomic => vec![Gpr(rng.register()), Gpr(rng.register()), memory(rng, 0)],
        Layout::Prefetch => {
            let offset = rng.number(0, 64) * 8;
            vec![Imm(rng.number(0, 6)), memory(rng, offset)]
        }
        _ => vector_case(rng, instruction, enc, size, round),
    }
}

/// The layouts whose operands are vector registers.
fn vector_case(
    rng: &mut Rng,
    instruction: &'static Instruction,
    enc: &Enc,
    size: Size,
    round: usize,
) -> Vec<Operand> {
    use Operand::{Gpr, Imm, Shift, Vec as V};

    let width = i64::try_from(size.element() * 8).unwrap();
    let lanes = i64::try_from(16 / size.element()).unwrap();

    match enc.layout {
        Layout::V3 => vec![V(rng.vector()), V(rng.vector()), V(rng.vector())],
        Layout::V2 => vec![V(rng.vector()), V(rng.vector())],
        Layout::ShiftRight => vec![
            V(rng.vector()),
            V(rng.vector()),
            Imm(rng.number(1, width + 1)),
        ],
        Layout::ShiftLeft => {
            // `shll #0` is `sxtl` to the assembler, the same bytes.
            vec![V(rng.vector()), V(rng.vector()), Imm(rng.number(0, width))]
        }
        Layout::Ext => vec![
            V(rng.vector()),
            V(rng.vector()),
            V(rng.vector()),
            Imm(rng.number(0, i64::try_from(size.bytes()).unwrap())),
        ],
        Layout::Table1 | Layout::Table2 | Layout::Table3 | Layout::Table4 => {
            let registers = match enc.layout {
                Layout::Table1 => 1,
                Layout::Table2 => 2,
                Layout::Table3 => 3,
                _ => 4,
            };
            let first = rng.vector();
            let mut out = vec![V(rng.vector())];

            out.extend((0..registers).map(|i| V((first + i) % 32)));
            out.push(V(rng.vector()));
            out
        }
        Layout::DupElement => vec![V(rng.vector()), V(rng.vector()), Imm(rng.number(0, lanes))],
        Layout::DupGpr => vec![V(rng.vector()), Gpr(rng.register())],
        Layout::InsertGpr => vec![
            V(rng.vector()),
            Imm(rng.number(0, lanes)),
            Gpr(rng.register()),
        ],
        Layout::InsertElement => vec![
            V(rng.vector()),
            Imm(rng.number(0, lanes)),
            V(rng.vector()),
            Imm(rng.number(0, lanes)),
        ],
        Layout::MoveElement => vec![
            Gpr(rng.register()),
            V(rng.vector()),
            Imm(rng.number(0, lanes)),
        ],
        Layout::MoveImm => {
            let mut out = vec![V(rng.vector()), Imm(rng.number(0, 256))];

            if round % 2 == 1 && size.element() > 1 {
                let by = rng.number(1, width / 8) * 8;

                out.push(Shift(0, u8::try_from(by).unwrap()));
            }

            out
        }
        Layout::Across => vec![V(rng.vector()), V(rng.vector())],
        Layout::V4 => (0..4).map(|_| V(rng.vector())).collect(),
        Layout::Xar => vec![
            V(rng.vector()),
            V(rng.vector()),
            V(rng.vector()),
            Imm(rng.number(0, 64)),
        ],
        _ => panic!("{} has no operands for {:?}", instruction.name, enc.layout),
    }
}
