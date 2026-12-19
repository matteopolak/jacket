//! Initialization of locals that nothing reads, or that only one side of a branch reads.
//!
//! Lowering fills a macro's parameter slots (a default message, the caller's location, the
//! argument list) before its body runs, so `assert(ok, "bad %", x)` builds all of them, twice
//! over, even though they are only looked at when it fails. This pass works on the IR, before
//! ops or machine code are made from it, and
//!
//! - drops the stores into a slot whose contents are never read (or only copied into another
//!   such slot), and
//! - moves the stores into a slot that is only read in one successor of a conditional branch to
//!   the start of that successor.
//!
//! A slot qualifies only when its address is used for nothing but storing into it, copying
//! from it, reading it and passing it on (not stored anywhere but into another such slot or
//! computed with), and every value it is set from has one definition, which holds in the block
//! the successor follows. A named variable of a function with debug information is never
//! touched, and [`sink_initializers`] applies the plan to the program for native output.
use super::{Callee, Func, GlobalId, Inst, Program, Term, Val, inst_vals, term_uses};

/// Where the instructions of a function run, if not where they are written.
pub struct Plan {
    /// Instructions to leave out: deleted, or moved to `front`.
    pub skip: Vec<Vec<bool>>,
    /// Instructions of another block that a block starts with, in order.
    pub front: Vec<Vec<(u32, u32)>>,
    /// The deleted instructions (the moved ones are in `front`).
    pub deleted: Vec<(u32, u32)>,
}

/// What an instruction does with an operand.
#[derive(Clone, Copy, PartialEq)]
enum Role {
    /// Stored into: a store's address, a copy's or zeroing's destination.
    Write,
    /// The base of a pointer addition.
    Derive,
    /// Read from: a load's address, a copy's source.
    Read,
    /// Stored as a value (the pointer escapes).
    Value,
    Other,
}

/// Marks a use in a block's terminator rather than an instruction.
const TERM: u32 = u32::MAX;

fn roles(inst: &Inst, f: &mut impl FnMut(Val, Role)) {
    match inst {
        Inst::Store {
            addr,
            value,
            ..
        } => {
            f(*addr, Role::Write);
            f(*value, Role::Value);
        }
        Inst::Copy {
            dst,
            src,
            ..
        } => {
            f(*dst, Role::Write);
            f(*src, Role::Read);
        }
        Inst::Zero {
            dst, ..
        } => f(*dst, Role::Write),
        Inst::PtrAdd {
            base,
            offset,
            ..
        } => {
            f(*base, Role::Derive);
            f(*offset, Role::Other);
        }
        Inst::Load {
            addr, ..
        } => f(*addr, Role::Read),
        other => inst_vals(other, &mut |_| {}, &mut |v| f(v, Role::Other)),
    }
}

pub fn plan(func: &Func, defs: &[u32], read_only: &dyn Fn(GlobalId) -> bool) -> Option<Plan> {
    // Nothing to fill or move without a slot.
    if func.slots.is_empty() {
        return None;
    }

    let mut sinker = Sinker::new(func, defs, read_only);

    sinker.collect_sites();
    sinker.assign_owners();
    sinker.find_live_slots();
    sinker.delete_dead();
    sinker.find_homes();

    for b in 0..func.blocks.len() {
        sinker.sink_out_of(b);
    }

    sinker.into_plan()
}

/// The analysis of one function: each pass fills in fields from the ones before it.
struct Sinker<'a> {
    func: &'a Func,
    defs: &'a [u32],
    read_only: &'a dyn Fn(GlobalId) -> bool,
    nslots: usize,
    /// Where each singly-defined value is defined.
    def_site: Vec<Option<(u32, u32)>>,
    /// Every use of every value: the uses of value `v` are `site_list[site_start[v]..site_start[v + 1]]`.
    site_start: Vec<u32>,
    site_list: Vec<(u32, u32, Role)>,
    /// The slot each address value points into: the result of `SlotAddr`, or of a pointer
    /// addition from one.
    owner: Vec<Option<u32>>,
    tracked: Vec<bool>,
    /// Slots a debugger shows as variables: their contents are the program's, whatever reads them.
    pinned: Vec<bool>,
    mentioned: Vec<bool>,
    /// The address values of each slot.
    members: Vec<Vec<Val>>,
    /// Slots something reads (or that escape): the rest are only written.
    live: Vec<bool>,
    skip: Vec<Vec<bool>>,
    deleted: Vec<(u32, u32)>,
    /// The number of predecessors of each block.
    preds: Vec<u32>,
    /// The block all of a slot's address values are defined in.
    home: Vec<Option<u32>>,
    split: Vec<bool>,
    /// `(block, slot)` for each live slot whole in a block, in block then slot order: the only
    /// slots moving out of the block can take.
    by_home: Vec<(u32, u32)>,
    /// Marks the slots of the set being agreed on; all false between uses, and sized on first use.
    marks: Vec<bool>,
    front: Vec<Vec<(u32, u32)>>,
}

impl<'a> Sinker<'a> {
    fn new(func: &'a Func, defs: &'a [u32], read_only: &'a dyn Fn(GlobalId) -> bool) -> Self {
        let n = func.vals.len();
        let nslots = func.slots.len();
        let nblocks = func.blocks.len();

        Self {
            func,
            defs,
            read_only,
            nslots,
            def_site: vec![None; n],
            site_start: Vec::new(),
            site_list: Vec::new(),
            owner: vec![None; n],
            tracked: vec![true; nslots],
            pinned: vec![false; nslots],
            mentioned: vec![false; nslots],
            members: vec![Vec::new(); nslots],
            live: vec![false; nslots],
            skip: func
                .blocks
                .iter()
                .map(|b| vec![false; b.insts.len()])
                .collect(),
            deleted: Vec::new(),
            preds: vec![0u32; nblocks],
            home: vec![None; nslots],
            split: vec![false; nslots],
            by_home: Vec::new(),
            marks: Vec::new(),
            front: vec![Vec::new(); nblocks],
        }
    }

    fn single(&self, v: Val) -> bool {
        self.defs[v.0 as usize] == 1
    }

    fn inst_at(&self, b: u32, i: u32) -> &'a Inst {
        &self.func.blocks[b as usize].insts[i as usize]
    }

    fn in_set(&self, set: &[bool], v: Val) -> bool {
        self.owner[v.0 as usize].is_some_and(|s| set[s as usize])
    }

    fn is_dead(&self, v: Val) -> bool {
        self.owner[v.0 as usize].is_some_and(|s| !self.live[s as usize])
    }

    /// The uses of value `v`.
    fn sites(&self, v: Val) -> &[(u32, u32, Role)] {
        let v = v.0 as usize;

        &self.site_list[self.site_start[v] as usize..self.site_start[v + 1] as usize]
    }

    /// Where each singly-defined value is defined, and every use of every value.
    fn collect_sites(&mut self) {
        let func = self.func;
        let mut start = vec![0u32; func.vals.len() + 1];

        for block in &func.blocks {
            for inst in &block.insts {
                roles(inst, &mut |v, _| start[v.0 as usize + 1] += 1);
            }

            term_uses(&block.term, &mut |v| start[v.0 as usize + 1] += 1);
        }

        for v in 0..func.vals.len() {
            start[v + 1] += start[v];
        }

        let mut next = start.clone();

        self.site_list = vec![(0, 0, Role::Other); start[func.vals.len()] as usize];

        for (b, block) in func.blocks.iter().enumerate() {
            for (i, inst) in block.insts.iter().enumerate() {
                inst_vals(
                    inst,
                    &mut |v| {
                        if self.defs[v.0 as usize] == 1 {
                            self.def_site[v.0 as usize] = Some((b as u32, i as u32));
                        }
                    },
                    &mut |_| {},
                );
                roles(inst, &mut |v, role| {
                    let at = &mut next[v.0 as usize];

                    self.site_list[*at as usize] = (b as u32, i as u32, role);
                    *at += 1;
                });
            }

            term_uses(&block.term, &mut |v| {
                let at = &mut next[v.0 as usize];

                self.site_list[*at as usize] = (b as u32, TERM, Role::Other);
                *at += 1;
            });
        }

        self.site_start = start;
    }

    /// Finds the slot each address value points into.
    fn assign_owners(&mut self) {
        let func = self.func;

        for block in &func.blocks {
            for inst in &block.insts {
                if let Inst::SlotAddr {
                    dst,
                    slot,
                } = inst
                {
                    self.mentioned[slot.0 as usize] = true;

                    if self.single(*dst) {
                        self.owner[dst.0 as usize] = Some(slot.0);
                    } else {
                        self.tracked[slot.0 as usize] = false;
                    }
                }
            }
        }

        for _ in 0..4 {
            let mut changed = false;

            for block in &func.blocks {
                for inst in &block.insts {
                    if let Inst::PtrAdd {
                        dst,
                        base,
                        ..
                    } = inst
                        && self.single(*dst)
                        && self.owner[dst.0 as usize].is_none()
                        && let Some(s) = self.owner[base.0 as usize]
                    {
                        self.owner[dst.0 as usize] = Some(s);
                        changed = true;
                    }
                }
            }

            if !changed {
                break;
            }
        }

        for (v, o) in self.owner.iter().enumerate() {
            if let Some(s) = *o {
                self.members[s as usize].push(Val(v as u32));
            }
        }

        if let Some(debug) = &func.debug {
            for var in &debug.vars {
                if let Some(s) = self.owner[var.addr.0 as usize] {
                    self.pinned[s as usize] = true;
                }
            }
        }
    }

    /// Whether something reads slot `s`, given the slots found live so far.
    fn reads_slot(&self, s: usize) -> bool {
        self.members[s].iter().any(|&v| {
            self.sites(v).iter().any(|&(b, i, role)| match role {
                Role::Write => false,
                Role::Derive => match self.inst_at(b, i) {
                    Inst::PtrAdd {
                        dst, ..
                    } => self.owner[dst.0 as usize] != Some(s as u32),
                    _ => true,
                },
                Role::Read => match (i != TERM).then(|| self.inst_at(b, i)) {
                    Some(Inst::Copy {
                        dst, ..
                    }) => match self.owner[dst.0 as usize] {
                        Some(t) => t as usize == s || self.live[t as usize],
                        None => true,
                    },
                    _ => true,
                },
                Role::Value | Role::Other => true,
            })
        })
    }

    /// Slots something reads (or that escape): the rest are only written.
    fn find_live_slots(&mut self) {
        for s in 0..self.nslots {
            self.live[s] = !self.tracked[s] || !self.mentioned[s] || self.pinned[s];
        }

        loop {
            let mut changed = false;

            for s in 0..self.nslots {
                if !self.live[s] && self.reads_slot(s) {
                    self.live[s] = true;
                    changed = true;
                }
            }

            if !changed {
                break;
            }
        }
    }

    /// Deletes the instructions that only fill slots nothing reads.
    fn delete_dead(&mut self) {
        let func = self.func;

        for (b, block) in func.blocks.iter().enumerate() {
            for (i, inst) in block.insts.iter().enumerate() {
                let dead = match inst {
                    Inst::SlotAddr {
                        dst, ..
                    }
                    | Inst::PtrAdd {
                        dst, ..
                    } => self.is_dead(*dst),
                    Inst::Store {
                        addr, ..
                    } => self.is_dead(*addr),
                    Inst::Copy {
                        dst, ..
                    }
                    | Inst::Zero {
                        dst, ..
                    } => self.is_dead(*dst),
                    _ => false,
                };

                if dead {
                    self.skip[b][i] = true;
                    self.deleted.push((b as u32, i as u32));
                }
            }
        }
    }

    /// The predecessor counts, and the block each slot's address values are defined in.
    fn find_homes(&mut self) {
        let func = self.func;

        if let Some(entry) = self.preds.first_mut() {
            *entry = 1;
        }

        for block in &func.blocks {
            for next in block.term.successor_ids() {
                self.preds[next.0 as usize] += 1;
            }
        }

        for (s, list) in self.members.iter().enumerate() {
            for v in list {
                let Some((b, _)) = self.def_site[v.0 as usize] else {
                    self.split[s] = true;
                    continue;
                };

                match self.home[s] {
                    None => self.home[s] = Some(b),
                    Some(h) if h != b => self.split[s] = true,
                    _ => {}
                }
            }
        }

        for s in 0..self.nslots {
            if let Some(h) = self.home[s]
                && self.live[s]
                && !self.split[s]
                && !self.pinned[s]
            {
                self.by_home.push((h, s as u32));
            }
        }

        self.by_home.sort_unstable();
    }

    /// Moves what block `b` does for a slot that only one successor reads into that successor.
    fn sink_out_of(&mut self, b: usize) {
        let Term::Branch {
            then_block,
            else_block,
            ..
        } = self.func.blocks[b].term
        else {
            return;
        };

        if then_block == else_block {
            return;
        }

        for x in [then_block.0 as usize, else_block.0 as usize] {
            if x == b || self.preds[x] != 1 {
                continue;
            }

            let first = self.by_home.partition_point(|&(h, _)| (h as usize) < b);
            let last = self.by_home.partition_point(|&(h, _)| (h as usize) <= b);

            if first == last {
                continue;
            }

            let mut marks = std::mem::take(&mut self.marks);

            marks.resize(self.nslots, false);

            let slots = self.agreeing_slots(&mut marks, first..last, b, x);
            let all = if slots.is_empty() {
                None
            } else {
                self.movable(b, x, &marks)
            };

            for &s in &slots {
                marks[s as usize] = false;
            }

            self.marks = marks;

            let Some(all) = all else {
                continue;
            };

            for &i in &all {
                self.skip[b][i as usize] = true;
                self.front[x].push((b as u32, i));
            }
        }
    }

    /// Whether the use of a slot's value at `(sb, i)` fits moving the slots in `set` from `b`
    /// into `x`.
    fn site_agrees(
        &self,
        set: &[bool],
        (b, x): (usize, usize),
        (sb, i): (u32, u32),
        role: Role,
    ) -> bool {
        if sb as usize == x {
            return role != Role::Value;
        }

        if sb as usize != b || i == TERM || self.skip[sb as usize][i as usize] {
            return sb as usize == b && i != TERM;
        }

        match (role, self.inst_at(sb, i)) {
            (Role::Derive, _) => true,
            (
                Role::Read,
                Inst::Copy {
                    dst, ..
                },
            ) => self.in_set(set, *dst),
            // The value was computed before the store, and the one definition it has holds
            // wherever the store runs after it.
            (
                Role::Write,
                Inst::Store {
                    value, ..
                },
            ) => self.single(*value),
            // An argument list points at its elements: a pointer into one slot of the set,
            // stored into another.
            (
                Role::Value,
                Inst::Store {
                    addr, ..
                },
            ) => self.in_set(set, *addr),
            (
                Role::Write,
                Inst::Zero {
                    ..
                },
            ) => true,
            (
                Role::Write,
                Inst::Copy {
                    src, ..
                },
            ) => {
                self.in_set(set, *src)
                    || self.def_site[src.0 as usize].is_some_and(|(db, di)| {
                        db as usize == b
                            && matches!(
                                self.inst_at(db, di),
                                Inst::GlobalAddr { global, .. }
                                    if (self.read_only)(*global)
                            )
                    })
            }
            _ => false,
        }
    }

    /// The slots of block `b` that can move into `x`: live, whole in `b`, and used the way
    /// moving allows. `marks` is true for exactly these slots when it returns, and the caller
    /// clears them again.
    fn agreeing_slots(
        &self,
        marks: &mut [bool],
        homed: std::ops::Range<usize>,
        b: usize,
        x: usize,
    ) -> Vec<u32> {
        let mut slots: Vec<u32> = self.by_home[homed].iter().map(|&(_, s)| s).collect();

        for &s in &slots {
            marks[s as usize] = true;
        }

        // Drop slots that something else reads or sets, until the rest agree.
        loop {
            let mut changed = false;

            slots.retain(|&s| {
                let ok = self.members[s as usize].iter().all(|&v| {
                    self.sites(v)
                        .iter()
                        .all(|&(sb, i, role)| self.site_agrees(marks, (b, x), (sb, i), role))
                });

                if !ok {
                    marks[s as usize] = false;
                    changed = true;
                }

                ok
            });

            if !changed {
                break;
            }
        }

        slots
    }

    /// The instructions of `b` that fill the slots in `set`, and the constants only they use;
    /// none if one of them takes a value that is not safe to recompute in `x`.
    fn movable(&self, b: usize, x: usize, set: &[bool]) -> Option<Vec<u32>> {
        let mut moved: Vec<u32> = Vec::new();

        for (i, inst) in self.func.blocks[b].insts.iter().enumerate() {
            if self.skip[b][i] {
                continue;
            }

            let takes = match inst {
                Inst::SlotAddr {
                    dst, ..
                }
                | Inst::PtrAdd {
                    dst, ..
                } => self.in_set(set, *dst),
                Inst::Store {
                    addr, ..
                } => self.in_set(set, *addr),
                Inst::Copy {
                    dst, ..
                }
                | Inst::Zero {
                    dst, ..
                } => self.in_set(set, *dst),
                _ => false,
            };

            if takes {
                moved.push(i as u32);
            }
        }

        let mut helpers: Vec<u32> = Vec::new();
        let mut sound = true;

        for &i in &moved {
            inst_vals(self.inst_at(b as u32, i), &mut |_| {}, &mut |v| {
                if self.in_set(set, v) {
                    return;
                }

                if !self.single(v) {
                    sound = false;
                    return;
                }

                let Some((db, di)) = self.def_site[v.0 as usize] else {
                    return;
                };

                if db as usize != b {
                    return;
                }

                if moved.contains(&di) || helpers.contains(&di) {
                    return;
                }

                let leaf = matches!(
                    self.inst_at(db, di),
                    Inst::IConst { .. } | Inst::FConst { .. } | Inst::GlobalAddr { .. }
                );
                let only_here = self.sites(v).iter().all(|&(ub, ui, _)| {
                    (ub as usize == x) || (ub as usize == b && ui != TERM && moved.contains(&ui))
                });

                if leaf && only_here && di < i {
                    helpers.push(di);
                }
            });
        }

        if !sound {
            return None;
        }

        let mut all: Vec<u32> = moved.into_iter().chain(helpers).collect();

        all.sort_unstable();
        all.dedup();
        Some(all)
    }

    fn into_plan(self) -> Option<Plan> {
        let any = !self.deleted.is_empty() || self.front.iter().any(|f| !f.is_empty());

        any.then_some(Plan {
            skip: self.skip,
            front: self.front,
            deleted: self.deleted,
        })
    }
}

/// Applies `plan` to `func`: the instructions it moved go to the front of their new blocks, the
/// ones it deleted are gone.
pub(super) fn apply(func: &mut Func, plan: &Plan) {
    let moved: Vec<Vec<Inst>> = plan
        .front
        .iter()
        .map(|list| {
            list.iter()
                .map(|&(b, i)| func.blocks[b as usize].insts[i as usize].clone())
                .collect()
        })
        .collect();

    for (b, (block, front)) in func.blocks.iter_mut().zip(moved).enumerate() {
        let old = std::mem::take(&mut block.insts);
        let mut insts = front;

        insts.extend(
            old.into_iter()
                .enumerate()
                .filter(|&(i, _)| !plan.skip[b][i])
                .map(|(_, inst)| inst),
        );
        block.insts = insts;
    }
}

/// How many instructions (and parameters) define each value of `func`.
pub(super) fn definitions(func: &Func) -> Vec<u32> {
    let mut defs = vec![0u32; func.vals.len()];

    for d in defs.iter_mut().take(func.sig.params.len()) {
        *d += 1;
    }

    for block in &func.blocks {
        for inst in &block.insts {
            inst_vals(inst, &mut |v| defs[v.0 as usize] += 1, &mut |_| {});
        }
    }

    defs
}

/// Moves the filling of temporaries that only one side of a branch reads into that side, and
/// drops the filling of the ones nothing reads, in every function of `program` that calls a
/// procedure flagged `cold` (what runs on failure, whose arguments are what only the failing
/// side reads). Compiled code runs this before its backend; the interpreter plans the same moves
/// when it builds its ops ([`plan`]).
///
/// ```
/// use jaic::ir::{Builder, Callee, Conv, FuncId, Inst, Program, Sig, Ty, sink_initializers};
///
/// fn sig(params: Vec<Ty>) -> Sig {
///     Sig {
///         params,
///         returns: vec![],
///         conv: Conv::Jai,
///         c_varargs: false,
///         c_fixed: 0,
///         c_abi: None,
///     }
/// }
///
/// // `if !ok { report(&message) }`, with the message set before the branch.
/// let mut b = Builder::new("check".into(), sig(vec![Ty::I8]));
/// let ok = b.param(0);
/// let slot = b.slot(8, 8);
/// let message = b.slot_addr(slot);
/// let text = b.iconst(Ty::I64, 7);
/// b.store(Ty::I64, message, text);
/// let (fail, done) = (b.new_block(), b.new_block());
/// b.branch(ok, done, fail);
/// b.switch_to(fail);
/// b.call(Callee::Func(FuncId(1)), vec![message], &[]);
/// b.jump(done);
/// b.switch_to(done);
/// b.ret(vec![]);
///
/// let mut report = Builder::new("report".into(), sig(vec![Ty::Ptr]));
/// report.ret(vec![]);
/// let mut report = report.finish();
/// report.cold = true;
///
/// let mut program = Program::default();
/// program.funcs.push(Some(b.finish()));
/// program.funcs.push(Some(report));
///
/// sink_initializers(&mut program);
///
/// let stores = |block: usize| {
///     let func = program.funcs[0].as_ref().unwrap();
///     func.blocks[block]
///         .insts
///         .iter()
///         .filter(|i| matches!(i, Inst::Store { .. }))
///         .count()
/// };
/// assert_eq!((stores(0), stores(1)), (0, 1));
/// ```
pub fn sink_initializers(program: &mut Program) {
    if crate::knobs::get().no_sink {
        return;
    }

    let read_only: Vec<bool> = program.globals.iter().map(|g| g.read_only).collect();
    let read_only = |g: GlobalId| read_only.get(g.0 as usize).copied().unwrap_or(false);
    let cold: Vec<bool> = program
        .funcs
        .iter()
        .map(|f| f.as_ref().is_some_and(|f| f.cold))
        .collect();

    for func in program.funcs.iter_mut().flatten() {
        // What one side of a branch alone reads is what a failure reports, so the analysis
        // looks only where a procedure that runs on failure (`@Cold`) is called.
        if !calls_cold(func, &cold) {
            continue;
        }

        let defs = definitions(func);

        if let Some(plan) = plan(func, &defs, &read_only) {
            apply(func, &plan);
        }
    }
}

/// Whether `func` calls one of the procedures flagged in `cold` directly.
fn calls_cold(func: &Func, cold: &[bool]) -> bool {
    func.blocks.iter().flat_map(|b| &b.insts).any(|inst| {
        matches!(
            inst,
            Inst::Call(call) if matches!(
                call.callee,
                Callee::Func(f) if cold.get(f.0 as usize).copied().unwrap_or(false)
            )
        )
    })
}
