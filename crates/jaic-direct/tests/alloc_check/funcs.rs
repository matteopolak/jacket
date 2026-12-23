//! Ours: random functions whose definitions dominate their uses.
use super::*;

/// A generated function and the symbols its `GlobalAddr` and `FuncAddr` resolve to.
pub struct Generated {
    pub func: Func,
}

pub(crate) struct Gen<'r, 'a> {
    rng: &'r mut Rng<'a>,
    b: Builder,
    /// Values available here, by type.
    avail: Vec<(Val, Ty)>,
    slots: Vec<SlotId>,
    budget: u32,
}

impl Gen<'_, '_> {
    fn val(&mut self, ty: Ty) -> Val {
        let v = self.b.new_val(ty);

        self.avail.push((v, ty));
        v
    }

    fn pick(&mut self, want: impl Fn(Ty) -> bool) -> Option<Val> {
        let n = self.avail.len() as u64;

        // Prefer recent values, as real code does, but reach back sometimes.
        for _ in 0..4 {
            let back = if self.rng.chance(3) {
                self.rng.below(n)
            } else {
                self.rng.below(n.min(6))
            };
            let (v, ty) = self.avail[(n - 1 - back) as usize];

            if want(ty) {
                return Some(v);
            }
        }

        let all: Vec<Val> = self
            .avail
            .iter()
            .filter(|(_, t)| want(*t))
            .map(|(v, _)| *v)
            .collect();

        self.rng.pick(&all)
    }

    fn int(&mut self) -> Val {
        self.pick(|t| matches!(t, Ty::I64 | Ty::I32))
            .expect("a parameter of each class is always available")
    }

    fn float(&mut self) -> Val {
        self.pick(|t| t == Ty::F64)
            .expect("a parameter of each class is always available")
    }

    fn ptr(&mut self) -> Val {
        if let Some(p) = self.pick(|t| t == Ty::Ptr)
            && !self.rng.chance(5)
        {
            return p;
        }

        let slot = self.rng.pick(&self.slots.clone()).expect("slots exist");
        let dst = self.val(Ty::Ptr);

        self.b.push(Inst::SlotAddr {
            dst,
            slot,
        });
        dst
    }

    fn iconst(&mut self) -> Val {
        let (ty, value) = match self.rng.below(5) {
            0 => (Ty::I64, self.rng.next()),
            1 => (Ty::I32, self.rng.below(1 << 32)),
            _ => (Ty::I64, self.rng.below(64).wrapping_sub(16)),
        };
        let dst = self.val(ty);

        self.b.push(Inst::IConst {
            dst,
            ty,
            value,
        });
        dst
    }

    fn inst(&mut self) {
        self.budget = self.budget.saturating_sub(1);

        match self.rng.below(22) {
            20 => {
                // Lowered clobber-first, with a copy into the scratch register.
                let a = self.int();
                let dst = self.val(Ty::I64);

                self.b.push(Inst::Un {
                    dst,
                    op: UnOp::Not,
                    ty: Ty::I64,
                    a,
                });
            }
            21 => {
                // Lowered with a register taken for no IR value.
                let src = self.int();
                let dst = self.val(Ty::I64);

                self.b.push(Inst::Conv {
                    dst,
                    op: ConvOp::ZExt,
                    from: Ty::I64,
                    to: Ty::I64,
                    src,
                });
            }
            0 | 1 => {
                self.iconst();
            }
            2..=4 => {
                let (a, b) = (self.int(), self.int());
                let op = *[BinOp::Add, BinOp::Sub, BinOp::And, BinOp::Xor, BinOp::Or]
                    .get(self.rng.below(5) as usize)
                    .unwrap();
                let dst = self.val(Ty::I64);

                self.b.push(Inst::Bin {
                    dst,
                    op,
                    ty: Ty::I64,
                    a,
                    b,
                });
            }
            5 => {
                let (a, b) = (self.float(), self.float());
                let dst = self.val(Ty::F64);

                self.b.push(Inst::Bin {
                    dst,
                    op: BinOp::FAdd,
                    ty: Ty::F64,
                    a,
                    b,
                });
            }
            6 => {
                let (a, b) = (self.int(), self.int());
                let dst = self.val(Ty::I64);

                self.b.push(Inst::Bin {
                    dst,
                    op: BinOp::SDiv,
                    ty: Ty::I64,
                    a,
                    b,
                });
            }
            7 => {
                let a = self.int();
                let dst = self.val(Ty::I64);

                self.b.push(Inst::Un {
                    dst,
                    op: UnOp::Neg,
                    ty: Ty::I64,
                    a,
                });
            }
            8 => {
                let src = self.int();
                let dst = self.val(Ty::F64);

                self.b.push(Inst::Conv {
                    dst,
                    op: ConvOp::SToF,
                    from: Ty::I64,
                    to: Ty::F64,
                    src,
                });
            }
            9 | 10 => {
                let addr = self.ptr();
                let ty = *[Ty::I64, Ty::F64, Ty::Ptr]
                    .get(self.rng.below(3) as usize)
                    .unwrap();
                let dst = self.val(ty);

                self.b.push(Inst::Load {
                    dst,
                    ty,
                    addr,
                });
            }
            11 | 12 => {
                let addr = self.ptr();
                let (ty, value) = if self.rng.chance(3) {
                    (Ty::F64, self.float())
                } else {
                    (Ty::I64, self.int())
                };

                self.b.push(Inst::Store {
                    ty,
                    addr,
                    value,
                });
            }
            13 | 14 => {
                let base = self.ptr();
                let offset = if self.rng.chance(4) {
                    self.int()
                } else {
                    let dst = self.b.new_val(Ty::I64);
                    let value = if self.rng.chance(8) {
                        1 << 20
                    } else {
                        self.rng.below(512)
                    };

                    self.b.push(Inst::IConst {
                        dst,
                        ty: Ty::I64,
                        value,
                    });
                    dst
                };
                let dst = self.val(Ty::Ptr);

                self.b.push(Inst::PtrAdd {
                    dst,
                    base,
                    offset,
                    inbounds: false,
                });
            }
            15 => {
                let (dst, src) = (self.ptr(), self.ptr());

                self.b.push(Inst::Copy {
                    dst,
                    src,
                    size: 16,
                });
            }
            16 => {
                let dst = self.val(Ty::Ptr);

                if self.rng.chance(2) {
                    self.b.push(Inst::GlobalAddr {
                        dst,
                        global: GlobalId(self.rng.below(3) as u32),
                    });
                } else {
                    self.b.push(Inst::FuncAddr {
                        dst,
                        func: FuncId(self.rng.below(3) as u32),
                    });
                }
            }
            17 => {
                let mut args = Vec::new();

                for _ in 0..self.rng.below(3) {
                    args.push(self.int());
                }

                for _ in 0..self.rng.below(3) {
                    args.push(self.float());
                }

                let results = match self.rng.below(3) {
                    0 => vec![],
                    1 => vec![self.val(Ty::I64)],
                    _ => vec![self.val(Ty::F64)],
                };

                self.b.push(Inst::Call(Box::new(CallInst {
                    results,
                    callee: Callee::Func(FuncId(0)),
                    args,
                    hint: jaic::ir::InlineHint::default(),
                })));
            }
            _ => {
                let (a, b) = (self.int(), self.int());
                let dst = self.val(Ty::I8);

                self.b.push(Inst::Cmp {
                    dst,
                    op: CmpOp::SLt,
                    ty: Ty::I64,
                    a,
                    b,
                });
            }
        }
    }

    fn straight(&mut self) {
        for _ in 0..=self.rng.below(6) {
            self.inst();
        }
    }

    /// A branch condition at the end of the current block: usually a compare just before it.
    fn cond(&mut self) -> Val {
        if self.rng.chance(4)
            && let Some(c) = self.pick(|t| t == Ty::I8)
        {
            return c;
        }

        let (a, b) = (self.int(), self.int());
        let b = if self.rng.chance(2) {
            self.iconst()
        } else {
            b
        };
        let dst = self.val(Ty::I8);

        self.b.push(Inst::Cmp {
            dst,
            op: CmpOp::Eq,
            ty: Ty::I64,
            a,
            b,
        });
        dst
    }

    fn region(&mut self, depth: u32) {
        let kind = if depth == 0 || self.budget == 0 {
            0
        } else {
            self.rng.below(4)
        };

        match kind {
            1 => {
                // A diamond.
                let c = self.cond();
                let (then_b, else_b, join) =
                    (self.b.new_block(), self.b.new_block(), self.b.new_block());

                self.b.branch(c, then_b, else_b);

                for arm in [then_b, else_b] {
                    let mark = self.avail.len();

                    self.b.switch_to(arm);
                    self.region(depth - 1);
                    self.b.jump(join);
                    self.avail.truncate(mark);
                }

                self.b.switch_to(join);
                self.straight();
            }
            2 => {
                // A loop: header, body, back edge, exit.
                let (header, body, exit) =
                    (self.b.new_block(), self.b.new_block(), self.b.new_block());

                self.b.jump(header);
                self.b.switch_to(header);
                self.straight();

                let c = self.cond();

                self.b.branch(c, body, exit);

                let mark = self.avail.len();

                self.b.switch_to(body);
                self.region(depth - 1);
                self.b.jump(header);
                self.avail.truncate(mark);
                self.b.switch_to(exit);
                self.straight();
            }
            3 => {
                self.region(depth - 1);
                self.region(depth - 1);
            }
            _ => self.straight(),
        }
    }
}

/// A random function from `rng`.
pub fn generate(rng: &mut Rng<'_>) -> Generated {
    let mut params = vec![Ty::I64, Ty::F64];

    if rng.chance(2) {
        params.push(Ty::Ptr);
    }

    if rng.chance(2) {
        params.push(Ty::F64);
    }

    let returns = match rng.below(3) {
        0 => vec![],
        1 => vec![Ty::I64],
        _ => vec![Ty::F64],
    };
    let sig = Sig {
        params: params.clone(),
        returns: returns.clone(),
        conv: Conv::Jai,
        c_varargs: false,
        c_fixed: 0,
        c_abi: None,
    };
    let mut b = Builder::new("f".into(), sig);
    let slots = (0..=rng.below(3))
        .map(|i| b.slot(8 << (i % 3), 8))
        .collect();
    let avail = params
        .iter()
        .enumerate()
        .map(|(i, &t)| (b.param(i), t))
        .collect();
    let budget = 8 + rng.below(56) as u32;
    let mut g = Gen {
        rng,
        b,
        avail,
        slots,
        budget,
    };

    g.region(3);

    let rets = returns
        .iter()
        .map(|&t| {
            if t == Ty::F64 {
                g.float()
            } else {
                g.int()
            }
        })
        .collect();

    g.b.ret(rets);

    let mut func = g.b.finish();

    // Shuffle the block order (the entry stays first): definitions may come after uses.
    let n = func.blocks.len();

    if n > 2 && g.rng.chance(3) {
        let mut order: Vec<usize> = (1..n).collect();

        for i in (1..order.len()).rev() {
            order.swap(i, g.rng.below(i as u64 + 1) as usize);
        }

        order.insert(0, 0);

        let mut new_of = vec![0u32; n];

        for (new, &old) in order.iter().enumerate() {
            new_of[old] = new as u32;
        }

        let mut blocks: Vec<Option<jaic::ir::Block>> = std::mem::take(&mut func.blocks)
            .into_iter()
            .map(Some)
            .collect();

        func.blocks = order.iter().map(|&o| blocks[o].take().unwrap()).collect();

        for block in &mut func.blocks {
            let fix = |b: &mut jaic::ir::BlockId| b.0 = new_of[b.0 as usize];

            match &mut block.term {
                Term::Jump(t) => fix(t),
                Term::Branch {
                    then_block,
                    else_block,
                    ..
                } => {
                    fix(then_block);
                    fix(else_block);
                }
                _ => {}
            }
        }
    }

    Generated {
        func,
    }
}
