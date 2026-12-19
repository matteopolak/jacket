//! Ours: the symbolic execution of a record.
use super::*;

/// What a register or a home holds, symbolically.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum Sv {
    Garbage,
    Val(u32),
    Const(i64),
    Frame(i64),
    Sym(u32, i64),
    Add(u32, i64),
}

pub(crate) fn add(x: Sv, k: i64) -> Sv {
    match x {
        Sv::Val(v) if k != 0 => Sv::Add(v, k),
        Sv::Val(v) => Sv::Val(v),
        Sv::Const(c) => Sv::Const(c.wrapping_add(k)),
        Sv::Frame(d) => Sv::Frame(d.wrapping_add(k)),
        Sv::Sym(s, d) => Sv::Sym(s, d.wrapping_add(k)),
        Sv::Add(v, d) if d.wrapping_add(k) == 0 => Sv::Val(v),
        Sv::Add(v, d) => Sv::Add(v, d.wrapping_add(k)),
        Sv::Garbage => Sv::Garbage,
    }
}

/// Executes `rec` of `func` symbolically. `Ok` with no complaint, else the first one.
///
/// Two passes: the first learns what each home is stored with, so a load that comes before its
/// store in block order (the definition's block is laid out later) knows what it reads; the
/// second checks everything.
pub fn check(func: &Func, rec: &Record, k: usize) -> Result<(), String> {
    let n = func.vals.len();
    let mut def_inst: Vec<Option<&Inst>> = vec![None; n];

    for block in &func.blocks {
        for inst in &block.insts {
            jaic::ir::inst_vals(
                inst,
                &mut |v| def_inst[v.0 as usize] = Some(inst),
                &mut |_| {},
            );
        }
    }

    let frame = Frame::new(func);
    let mut canon: Vec<Sv> = (0..n).map(|v| Sv::Val(v as u32)).collect();

    // A PtrAdd's base may be defined later in the list; a few rounds settle chains.
    for _ in 0..8 {
        for v in 0..n {
            canon[v] = match def_inst[v] {
                Some(Inst::IConst {
                    ty,
                    value,
                    ..
                }) => Sv::Const(sext(*ty, *value)),
                Some(Inst::SlotAddr {
                    slot, ..
                }) => Sv::Frame(i64::from(frame.slot(*slot))),
                Some(
                    inst @ (Inst::GlobalAddr {
                        ..
                    }
                    | Inst::FuncAddr {
                        ..
                    }),
                ) => Sv::Sym(sym_of(inst).unwrap().0, 0),
                Some(Inst::PtrAdd {
                    base,
                    offset,
                    ..
                }) => match canon[offset.0 as usize] {
                    Sv::Const(c) => add(canon[base.0 as usize], c),
                    _ => Sv::Val(v as u32),
                },
                _ => Sv::Val(v as u32),
            };
        }
    }

    let mut allowed = all_regs(k);

    for r in [R0, R1, F0, F1, SCRATCH] {
        allowed.insert(r);
    }

    let slots: Vec<(i64, i64)> = (0..func.slots.len())
        .map(|i| {
            let at = i64::from(frame.slot(SlotId(i as u32)));

            (at, at + func.slots[i].size as i64)
        })
        .collect();
    let ck = Checker {
        canon,
        regs: [Sv::Garbage; 64],
        allowed,
        slots,
    };
    let first = ck.exec(rec, None)?;

    ck.exec(rec, Some(&first)).map(|_| ())
}

pub(crate) struct Checker {
    canon: Vec<Sv>,
    regs: [Sv; 64],
    allowed: RegSet,
    slots: Vec<(i64, i64)>,
}

impl Checker {
    fn reg(&self, r: PReg, what: &str) -> Result<Sv, String> {
        if !self.allowed.contains(r) {
            return Err(format!(
                "{what}: {r:?} is not a register the allocator may use"
            ));
        }

        Ok(self.regs[r.index()])
    }

    fn read(&self, r: PReg, what: &str) -> Result<Sv, String> {
        match self.reg(r, what)? {
            Sv::Garbage => Err(format!("{what}: {r:?} holds nothing")),
            x => Ok(x),
        }
    }

    fn addr(&self, a: &Addr, what: &str) -> Result<Sv, String> {
        if a.index.is_some() {
            return Err(format!("{what}: an index the machine does not take"));
        }

        let k = i64::from(a.disp);

        Ok(match a.base {
            AddrBase::Frame => Sv::Frame(k),
            AddrBase::Sym(s) => Sv::Sym(s.0, k),
            AddrBase::Reg(r) => add(self.read(r, what)?, k),
        })
    }

    /// One pass. `known`: what each home is stored with (the first pass's result); without it,
    /// operands are not checked.
    fn exec(
        &self,
        rec: &Record,
        known: Option<&BTreeMap<i32, Sv>>,
    ) -> Result<BTreeMap<i32, Sv>, String> {
        let mut ck = Checker {
            canon: self.canon.clone(),
            regs: [Sv::Garbage; 64],
            allowed: self.allowed,
            slots: self.slots.clone(),
        };
        let checking = known.is_some();
        let mut homes: BTreeMap<i32, Sv> = BTreeMap::new();
        // (home, what) stored in the block that defines it, after the definition.
        let mut stored_at_def: BTreeSet<(i32, Sv)> = BTreeSet::new();
        let mut defined_here: BTreeSet<Sv> = BTreeSet::new();
        let mut stored_here: BTreeSet<i32> = BTreeSet::new();
        let mut reads_elsewhere: Vec<(i32, Sv, usize)> = Vec::new();
        let mut stack: Vec<Sv> = Vec::new();

        for (at, ev) in rec.evs.iter().enumerate() {
            let what = || format!("event {at} {ev:?}");

            match ev {
                Ev::Block(_) => {
                    ck.regs = [Sv::Garbage; 64];
                    defined_here.clear();
                    stored_here.clear();
                }
                Ev::Mov(d, s) => {
                    if d.class() != s.class() {
                        return Err(format!("{}: across classes", what()));
                    }

                    let x = ck.read(*s, &what())?;

                    ck.reg(*d, &what())?;
                    ck.regs[d.index()] = x;
                }
                Ev::Const(ty, d, bits) => {
                    ck.reg(*d, &what())?;
                    ck.regs[d.index()] = Sv::Const(sext(*ty, *bits));
                }
                Ev::Lea(d, a) => {
                    let x = ck.addr(a, &what())?;

                    ck.reg(*d, &what())?;
                    ck.regs[d.index()] = x;
                }
                Ev::Store(disp, s) => {
                    let x = ck.read(*s, &what())?;
                    let d = i64::from(*disp);

                    if ck.slots.iter().any(|&(lo, hi)| d + 8 > lo && d < hi) {
                        return Err(format!("{}: a home overlaps a slot", what()));
                    }

                    if let Some(old) = homes.insert(*disp, x)
                        && old != x
                    {
                        return Err(format!("{}: home holds {old:?} and now {x:?}", what()));
                    }

                    stored_here.insert(*disp);

                    if defined_here.contains(&x) {
                        stored_at_def.insert((*disp, x));
                    }
                }
                Ev::Load(d, disp) => {
                    ck.reg(*d, &what())?;

                    let x = if stored_here.contains(disp) {
                        homes[disp]
                    } else {
                        let x = known
                            .and_then(|k| k.get(disp).copied())
                            .unwrap_or(Sv::Const(i64::from(*disp) ^ 0x5eed_0000_0000));

                        reads_elsewhere.push((*disp, x, at));
                        x
                    };

                    ck.regs[d.index()] = x;
                }
                Ev::Op {
                    uses,
                    kills,
                    defs,
                } => {
                    for (v, operand) in uses {
                        let want = ck.canon[v.0 as usize];
                        let got = match operand {
                            Operand::Reg(r) if checking => ck.read(*r, &what())?,
                            Operand::Reg(r) => ck.reg(*r, &what())?,
                            Operand::Imm(i) => Sv::Const(*i),
                            Operand::Addr(a) if checking => ck.addr(a, &what())?,
                            Operand::Addr(_) => want,
                        };

                        if checking && got != want {
                            return Err(format!(
                                "{}: operand {} should be {want:?} but is {got:?}",
                                what(),
                                v.0
                            ));
                        }
                    }

                    for r in kills.iter() {
                        ck.regs[r.index()] = Sv::Garbage;
                    }

                    for (v, r) in defs {
                        ck.reg(*r, &what())?;
                        ck.regs[r.index()] = ck.canon[v.0 as usize];
                        defined_here.insert(ck.canon[v.0 as usize]);
                    }
                }
                Ev::Def(v, r) => {
                    ck.reg(*r, &what())?;
                    ck.regs[r.index()] = ck.canon[v.0 as usize];
                    defined_here.insert(ck.canon[v.0 as usize]);
                }
                Ev::Lazy(_) => {}
                Ev::Push(r) => {
                    let x = ck.reg(*r, &what())?;

                    stack.push(x);
                }
                Ev::Pop(r) => {
                    ck.reg(*r, &what())?;
                    ck.regs[r.index()] = stack
                        .pop()
                        .ok_or_else(|| format!("{}: the stack is empty", what()))?;
                }
            }
        }

        if checking {
            // A home read in another block than its store holds a value stored in its own block.
            for (disp, x, at) in reads_elsewhere {
                if !stored_at_def.contains(&(disp, x)) {
                    return Err(format!(
                        "event {at}: reads home {disp} ({x:?}), which no definition's block stored"
                    ));
                }
            }
        }

        Ok(homes)
    }
}
