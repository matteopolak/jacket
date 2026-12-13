//! Finds a compiler temporary whose address outlives its procedure.
//!
//! Lowering copies a value to a fresh stack slot when it needs an address the value does not
//! have (a constant indexed in place, an argument passed by pointer). That copy dies when the
//! procedure returns, so its address must never be returned, written to result memory or stored
//! in a global: if it is, lowering picked a temporary where the language promises storage that
//! lasts, and the program reads stale stack later. User locals are not tracked here; returning
//! their address is the program's own mistake.
use std::cell::Cell;

use super::insts::{Inst, Intrinsic, Term};
use super::{BinOp, ConvOp, Func, SlotId, Val};

/// Where a compiler temporary's address went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Escape {
    /// A procedure result.
    Returned,
    /// Memory of an aggregate result, which the caller reads after the return.
    ResultMemory,
    /// A global.
    Global,
}

/// A temporary whose address leaves its procedure, and how.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Escaping {
    pub slot: SlotId,
    pub how: Escape,
}

/// What a value points into, when it is an address.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Root {
    None,
    /// Not known to point anywhere, and an instruction has already used it that way.
    Missed,
    Slot(u32),
    Global,
    Out,
}

/// The temporary whose address a slot holds somewhere in it.
#[derive(Clone, Copy, Default)]
struct Hold {
    temp: Option<u32>,
    /// A load or copy read the slot before it held anything.
    missed: bool,
}

/// The first compiler temporary of `func` (a slot in `temps`) whose address, or an address
/// derived from it by an offset, a cast or integer arithmetic, is returned, stored in result
/// memory (behind one of `outs`, the incoming result pointers) or stored in a global. Addresses
/// are followed through stack memory: a pointer stored in a slot and loaded back is still the
/// same pointer. The analysis ignores control flow, so a slot that ever holds a temporary's
/// address is taken to hold it everywhere.
///
/// ```
/// use jaic::ir::{Builder, Conv, Escape, Sig, Ty, escaping_temporary};
///
/// // `return *TABLE[1]` with `TABLE` copied to the stack.
/// let sig = Sig {
///     params: vec![],
///     returns: vec![Ty::Ptr],
///     conv: Conv::Jai,
///     c_varargs: false,
///     c_fixed: 0,
///     c_abi: None,
/// };
/// let mut b = Builder::new("entry".into(), sig);
/// let copy = b.slot(16, 8);
/// let table = b.slot_addr(copy);
/// let element = b.ptr_offset(table, 8);
///
/// b.ret(vec![element]);
/// let func = b.finish();
/// let escaping = escaping_temporary(&func, &[copy], &[]);
///
/// assert_eq!(escaping.map(|e| e.how), Some(Escape::Returned));
/// ```
pub fn escaping_temporary(func: &Func, temps: &[SlotId], outs: &[Val]) -> Option<Escaping> {
    analyze(func, temps, outs).0
}

/// [`escaping_temporary`] and how many times it read the function's instructions.
fn analyze(func: &Func, temps: &[SlotId], outs: &[Val]) -> (Option<Escaping>, u32) {
    if temps.is_empty() {
        return (None, 0);
    }

    let mut flow = Flow {
        temp: vec![false; func.slots.len()],
        root: vec![Cell::new(Root::None); func.vals.len()],
        holds: vec![Hold::default(); func.slots.len()],
        changed: false,
        passes: 0,
    };

    for s in temps {
        flow.temp[s.0 as usize] = true;
    }

    for out in outs {
        flow.root[out.0 as usize].set(Root::Out);
    }

    // Each pass only adds facts, and a fact is only missed by an instruction that read its
    // value or slot before it was known (a use laid out before its definition, a load before
    // the store it follows), so another pass runs only when that happened.
    loop {
        flow.changed = false;
        flow.passes += 1;

        for inst in func.blocks.iter().flat_map(|b| &b.insts) {
            if let Some(escaping) = flow.inst(inst) {
                return (Some(escaping), flow.passes);
            }
        }

        if !flow.changed {
            break;
        }
    }

    let returned = func.blocks.iter().find_map(|block| match &block.term {
        Term::Ret(values) => values.iter().find_map(|&v| {
            flow.temporary(v).map(|s| Escaping {
                slot: SlotId(s),
                how: Escape::Returned,
            })
        }),
        _ => None,
    });

    (returned, flow.passes)
}

/// What is known so far about where a function's addresses point.
struct Flow {
    /// Whether each slot is a compiler temporary.
    temp: Vec<bool>,
    /// What each value points into.
    root: Vec<Cell<Root>>,
    holds: Vec<Hold>,
    /// A fact arrived that an earlier instruction of this pass had asked for.
    changed: bool,
    passes: u32,
}

impl Flow {
    /// What `v` points into. An unknown answer is remembered, so a later fact for `v` is known
    /// to arrive too late for this pass.
    fn root(&self, v: Val) -> Root {
        let at = &self.root[v.0 as usize];

        match at.get() {
            Root::None => {
                at.set(Root::Missed);
                Root::None
            }
            Root::Missed => Root::None,
            known => known,
        }
    }

    /// The temporary `v` points into.
    fn temporary(&self, v: Val) -> Option<u32> {
        match self.root(v) {
            Root::Slot(s) if self.temp[s as usize] => Some(s),
            _ => None,
        }
    }

    /// The temporary whose address the memory at `v` holds.
    fn held(&mut self, v: Val) -> Option<u32> {
        match self.root(v) {
            Root::Slot(h) => {
                let hold = &mut self.holds[h as usize];

                hold.missed |= hold.temp.is_none();
                hold.temp
            }
            _ => None,
        }
    }

    fn set(&mut self, dst: Val, r: Root) {
        let at = &self.root[dst.0 as usize];

        if matches!(at.get(), Root::None | Root::Missed) && r != Root::None {
            self.changed |= at.get() == Root::Missed;
            at.set(r);
        }
    }

    /// A pointer into temporary `s` was written where `to` points.
    fn wrote(&mut self, to: Val, s: u32) -> Option<Escaping> {
        let how = match self.root(to) {
            Root::Slot(h) => {
                let hold = &mut self.holds[h as usize];

                if hold.temp.is_none() {
                    hold.temp = Some(s);
                    self.changed |= hold.missed;
                }

                return None;
            }
            Root::Global => Escape::Global,
            Root::Out => Escape::ResultMemory,
            // `root` reports `Missed` as `None`.
            Root::None | Root::Missed => return None,
        };

        Some(Escaping {
            slot: SlotId(s),
            how,
        })
    }

    fn inst(&mut self, inst: &Inst) -> Option<Escaping> {
        match inst {
            Inst::SlotAddr {
                dst,
                slot,
            } => self.set(*dst, Root::Slot(slot.0)),
            Inst::GlobalAddr {
                dst, ..
            } => self.set(*dst, Root::Global),
            Inst::PtrAdd {
                dst,
                base,
                offset,
                ..
            } => {
                let r = match self.root(*base) {
                    Root::None => self.root(*offset),
                    r => r,
                };

                self.set(*dst, r);
            }
            // A pointer seen as an integer of any width is still the pointer.
            Inst::Conv {
                dst,
                src,
                op: ConvOp::Bitcast | ConvOp::ZExt | ConvOp::SExt | ConvOp::Trunc,
                ..
            } => self.set(*dst, self.root(*src)),
            Inst::Bin {
                dst,
                op,
                a,
                b,
                ..
            } => {
                let (ra, rb) = (self.root(*a), self.root(*b));
                let r = match op {
                    // An address plus or masked with a number is still that address.
                    BinOp::Add | BinOp::And | BinOp::Or if ra == Root::None => rb,
                    BinOp::Add | BinOp::And | BinOp::Or => ra,
                    // The difference of two addresses is a distance, not an address.
                    BinOp::Sub if rb == Root::None => ra,
                    _ => Root::None,
                };

                self.set(*dst, r);
            }
            Inst::Load {
                dst,
                addr,
                ..
            } => {
                if let Some(s) = self.held(*addr) {
                    self.set(*dst, Root::Slot(s));
                }
            }
            Inst::Store {
                addr,
                value,
                ..
            } => return self.temporary(*value).and_then(|s| self.wrote(*addr, s)),
            Inst::Copy {
                dst,
                src,
                ..
            } => return self.held(*src).and_then(|s| self.wrote(*dst, s)),
            Inst::Intrinsic(i) => match i.op {
                Intrinsic::Memcpy => {
                    return self.held(i.args[1]).and_then(|s| self.wrote(i.args[0], s));
                }
                Intrinsic::AtomicStore(_) | Intrinsic::VolatileStore => {
                    return self
                        .temporary(i.args[1])
                        .and_then(|s| self.wrote(i.args[0], s));
                }
                _ => {}
            },
            _ => {}
        }

        None
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Builder, Conv, Sig, Ty};
    use super::*;

    fn builder(params: Vec<Ty>, returns: Vec<Ty>) -> Builder {
        Builder::new(
            "f".into(),
            Sig {
                params,
                returns,
                conv: Conv::Jai,
                c_varargs: false,
                c_fixed: 0,
                c_abi: None,
            },
        )
    }

    /// `slot0` holds a temporary of 16 bytes; returns its address and its slot.
    fn temporary(b: &mut Builder) -> (Val, SlotId) {
        let slot = b.slot(16, 8);
        (b.slot_addr(slot), slot)
    }

    /// How many times the analysis read the instructions of `func`.
    fn passes(func: &Func, temps: &[SlotId], outs: &[Val]) -> u32 {
        analyze(func, temps, outs).1
    }

    #[test]
    fn a_function_whose_facts_arrive_in_order_is_read_once() {
        let mut b = builder(vec![], vec![Ty::Ptr]);
        let (addr, slot) = temporary(&mut b);
        let local = b.alloca(8, 8);

        b.store(Ty::Ptr, local, addr);
        let loaded = b.load(Ty::Ptr, local);
        let element = b.ptr_offset(loaded, 8);

        b.ret(vec![element]);
        let func = b.finish();

        assert_eq!(passes(&func, &[slot], &[]), 1);
        assert_eq!(
            escaping_temporary(&func, &[slot], &[]).map(|e| e.how),
            Some(Escape::Returned)
        );
    }

    #[test]
    fn a_temporary_stored_in_a_block_laid_out_after_its_load_is_still_found() {
        // The load sits in a block that comes first in the function but runs after the store
        // (a loop's exit created before its body), so one read cannot see the stored address.
        let mut b = builder(vec![], vec![Ty::Ptr]);
        let (addr, slot) = temporary(&mut b);
        let local = b.alloca(8, 8);
        let (exit, body) = (b.new_block(), b.new_block());

        b.terminate(Term::Jump(body));
        b.switch_to(exit);
        let loaded = b.load(Ty::Ptr, local);

        b.ret(vec![loaded]);
        b.switch_to(body);
        b.store(Ty::Ptr, local, addr);
        b.terminate(Term::Jump(exit));
        let func = b.finish();

        assert_eq!(passes(&func, &[slot], &[]), 2);
        assert_eq!(
            escaping_temporary(&func, &[slot], &[]).map(|e| e.how),
            Some(Escape::Returned)
        );
    }

    #[test]
    fn an_offset_into_a_returned_temporary_is_reported() {
        let mut b = builder(vec![], vec![Ty::Ptr]);
        let (addr, slot) = temporary(&mut b);
        let element = b.ptr_offset(addr, 8);

        b.ret(vec![element]);
        let func = b.finish();

        assert_eq!(
            escaping_temporary(&func, &[slot], &[]),
            Some(Escaping {
                slot,
                how: Escape::Returned,
            })
        );
    }

    #[test]
    fn a_returned_user_slot_or_a_distance_between_temporaries_is_not() {
        let mut b = builder(vec![], vec![Ty::Ptr, Ty::I64]);
        let (addr, slot) = temporary(&mut b);
        let local = b.alloca(8, 8);
        let element = b.ptr_offset(addr, 8);
        let (a, e) = (
            b.conv(super::super::ConvOp::Bitcast, Ty::Ptr, Ty::I64, addr),
            b.conv(super::super::ConvOp::Bitcast, Ty::Ptr, Ty::I64, element),
        );
        let distance = b.bin(BinOp::Sub, Ty::I64, e, a);

        b.ret(vec![local, distance]);
        let func = b.finish();

        assert_eq!(escaping_temporary(&func, &[slot], &[]), None);
    }

    #[test]
    fn a_temporary_kept_in_a_local_and_returned_from_there_is_reported() {
        let mut b = builder(vec![], vec![Ty::Ptr]);
        let (addr, slot) = temporary(&mut b);
        let local = b.alloca(8, 8);

        b.store(Ty::Ptr, local, addr);
        let loaded = b.load(Ty::Ptr, local);

        b.ret(vec![loaded]);
        let func = b.finish();

        assert_eq!(
            escaping_temporary(&func, &[slot], &[]).map(|e| e.how),
            Some(Escape::Returned)
        );
    }

    #[test]
    fn a_temporary_stored_in_result_memory_or_a_global_is_reported() {
        let mut b = builder(vec![Ty::Ptr], vec![]);
        let out = b.param(0);
        let (addr, slot) = temporary(&mut b);

        b.store(Ty::Ptr, out, addr);
        b.ret(vec![]);
        let func = b.finish();

        assert_eq!(
            escaping_temporary(&func, &[slot], &[out]).map(|e| e.how),
            Some(Escape::ResultMemory)
        );

        let mut b = builder(vec![], vec![]);
        let (addr, slot) = temporary(&mut b);
        let global = b.global_addr(super::super::GlobalId(0));
        let field = b.ptr_offset(global, 8);

        b.store(Ty::Ptr, field, addr);
        b.ret(vec![]);
        let func = b.finish();

        assert_eq!(
            escaping_temporary(&func, &[slot], &[]).map(|e| e.how),
            Some(Escape::Global)
        );
    }

    #[test]
    fn a_struct_holding_a_temporary_copied_to_result_memory_is_reported() {
        let mut b = builder(vec![Ty::Ptr], vec![]);
        let out = b.param(0);
        let (addr, slot) = temporary(&mut b);
        let pair = b.alloca(16, 8);

        b.store(Ty::Ptr, pair, addr);
        b.copy(out, pair, 16);
        b.ret(vec![]);
        let func = b.finish();

        assert_eq!(
            escaping_temporary(&func, &[slot], &[out]).map(|e| e.how),
            Some(Escape::ResultMemory)
        );
    }
}
