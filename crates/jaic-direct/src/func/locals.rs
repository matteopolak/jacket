//! Local pointer variables that hold the address of a local or a global wherever they are read,
//! so what is read from one needs no null check: the variable of `for *`, `p := *thing;`.
//!
//! A slot is one when its address is used for nothing but direct loads and stores, every store
//! puts an address in it that is real whatever happens at run time, and every path to a load of
//! it has stored to it. The last keeps a variable declared `---` and read first checked.
//!
//! This is the part of `jaic::ir::NullChecks` that costs little: one walk over the function's
//! addresses, loads and stores, which relies on the lowering's analysis to know whether an
//! address is used for anything else, and a bit per variable and block where a variable
//! qualifies.
use jaic::ir::{Inst, Ty, Val};

use super::cx::FuncCx;

/// How many variables of one function are followed: the bits of a word.
const MAX_LOCALS: usize = 64;

/// How many offsets are followed from an address back to what it is an offset from.
const MAX_CHAIN: usize = 8;

/// The working memory, kept from function to function.
#[derive(Default)]
pub struct Locals {
    /// The values that are addresses of slots, and their slots.
    addresses: Vec<(Val, u32)>,
    /// Per value: how many loads and stores are through it.
    direct: Vec<u16>,
    /// Per slot: [`SEEN`] and [`SPOILT`].
    state: Vec<u8>,
    /// Per slot that qualifies: 1 + its bit.
    bit: Vec<u8>,
    /// The loads and stores of pointer variables, in block order.
    events: Vec<Event>,
    /// Per block: the variables stored to in it, and those stored to on every path into it.
    stores: Vec<u64>,
    assigned: Vec<u64>,
    /// The result: the values loaded from a variable that qualifies.
    found: Vec<Val>,
}

/// A direct load or store of a pointer variable.
struct Event {
    block: u32,
    slot: u32,
    /// The value loaded, or `None` for a store.
    load: Option<Val>,
}

/// A real address is stored in the slot.
const SEEN: u8 = 1;
/// Something else is stored in it, or its address is used for something else.
const SPOILT: u8 = 2;

impl Locals {
    /// Every value loaded from such a variable in the function of `cx`. `trusted` says whether
    /// the frontend vouches for a value.
    pub fn loads(&mut self, cx: &FuncCx<'_>, trusted: &dyn Fn(Val) -> bool) -> &[Val] {
        self.found.clear();

        if !cx.func().slots.is_empty() {
            self.walk(cx, trusted);

            if self.number() {
                self.flow(cx);
                self.replay();
            }
        }

        &self.found
    }

    /// The bit of the variable in `slot`, or 0.
    fn mask(&self, slot: u32) -> u64 {
        match self.bit[slot as usize] {
            0 => 0,
            bit => 1 << (bit - 1),
        }
    }

    /// Notes what is stored in each slot, which slots' addresses are used for more than that,
    /// and where pointers are loaded and stored.
    fn walk(&mut self, cx: &FuncCx<'_>, trusted: &dyn Fn(Val) -> bool) {
        let func = cx.func();

        self.state.clear();
        self.state.resize(func.slots.len(), 0);
        self.direct.clear();
        self.direct.resize(func.vals.len(), 0);
        self.addresses.clear();
        self.events.clear();

        for (b, block) in func.blocks.iter().enumerate() {
            let block_index = b as u32;

            for inst in &block.insts {
                match inst {
                    Inst::SlotAddr {
                        dst,
                        slot,
                    } => self.addresses.push((*dst, slot.0)),
                    Inst::Load {
                        dst,
                        ty,
                        addr,
                    } => {
                        if let Some(slot) = self.through(cx, *addr)
                            && *ty == Ty::Ptr
                        {
                            self.events.push(Event {
                                block: block_index,
                                slot,
                                load: Some(*dst),
                            });
                        }
                    }
                    Inst::Store {
                        ty,
                        addr,
                        value,
                    } => {
                        if let Some(slot) = self.through(cx, *addr) {
                            let real = *ty == Ty::Ptr && real(cx, trusted, *value);

                            self.state[slot as usize] |= if real {
                                SEEN
                            } else {
                                SPOILT
                            };
                            self.events.push(Event {
                                block: block_index,
                                slot,
                                load: None,
                            });
                        }
                    }
                    _ => {}
                }
            }
        }

        // An address with a use that is not one of those loads and stores is out of sight.
        for &(address, slot) in &self.addresses {
            let uses = cx.info(address).uses;

            if uses == u16::MAX || uses != self.direct[address.0 as usize] {
                self.state[slot as usize] |= SPOILT;
            }
        }
    }

    /// Counts an access through `addr` when it is a slot's address, and gives the slot.
    fn through(&mut self, cx: &FuncCx<'_>, addr: Val) -> Option<u32> {
        let Some(Inst::SlotAddr {
            slot, ..
        }) = cx.def(addr)
        else {
            return None;
        };
        let count = &mut self.direct[addr.0 as usize];

        *count = count.saturating_add(1);
        Some(slot.0)
    }

    /// Gives each variable that qualifies a bit; whether there is one.
    fn number(&mut self) -> bool {
        let mut next = 0;

        self.bit.clear();
        self.bit.resize(self.state.len(), 0);

        for (slot, &state) in self.state.iter().enumerate() {
            if state == SEEN && next < MAX_LOCALS {
                next += 1;
                self.bit[slot] = next as u8;
            }
        }

        next > 0
    }

    /// The variables stored to on every path into each block.
    fn flow(&mut self, cx: &FuncCx<'_>) {
        let blocks = &cx.func().blocks;

        self.stores.clear();
        self.stores.resize(blocks.len(), 0);

        for i in 0..self.events.len() {
            let event = &self.events[i];

            if event.load.is_none() {
                let (block, mask) = (event.block as usize, self.mask(event.slot));

                self.stores[block] |= mask;
            }
        }

        // Everything, except at the entry, less what some path does not provide, until nothing
        // changes.
        self.assigned.clear();
        self.assigned.resize(blocks.len(), u64::MAX);

        if let Some(entry) = self.assigned.first_mut() {
            *entry = 0;
        }

        let mut again = true;

        while again {
            again = false;

            for (b, block) in blocks.iter().enumerate() {
                let out = self.assigned[b] | self.stores[b];

                for next in (0..).map_while(|i| block.term.successor(i)) {
                    let next = next.0 as usize;
                    let into = &mut self.assigned[next];

                    // A block further on is still to be visited in this pass.
                    again |= *into & !out != 0 && next <= b;
                    *into &= out;
                }
            }
        }
    }

    /// Goes through the loads and stores in order, noting the loads that follow a store on
    /// every path.
    fn replay(&mut self) {
        let mut block = u32::MAX;
        let mut assigned = 0;

        for event in &self.events {
            if event.block != block {
                block = event.block;
                assigned = self.assigned[block as usize];
            }

            let mask = self.mask(event.slot);

            match event.load {
                Some(dst) if assigned & mask != 0 => self.found.push(dst),
                Some(_) => {}
                None => assigned |= mask,
            }
        }
    }
}

/// Whether `v` is a real address whatever happens at run time.
fn real(cx: &FuncCx<'_>, trusted: &dyn Fn(Val) -> bool, mut v: Val) -> bool {
    for _ in 0..MAX_CHAIN {
        if trusted(v) {
            return true;
        }

        match cx.def(v) {
            Some(
                Inst::SlotAddr {
                    ..
                }
                | Inst::GlobalAddr {
                    ..
                }
                | Inst::FuncAddr {
                    ..
                }
                | Inst::ForeignAddr {
                    ..
                },
            ) => return true,
            // An offset from a real address is one: the loop variable of `for *`.
            Some(Inst::PtrAdd {
                base, ..
            }) => v = *base,
            _ => return false,
        }
    }

    false
}
