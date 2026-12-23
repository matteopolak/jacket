//! `#asm ARM64` blocks: the block's variables go to the registers its words name, the words are
//! placed verbatim and the variables it writes are stored back.
//!
//! The registers the allocator hands out are clobbered, so it moves what lives there; the
//! callee-saved ones the block takes are saved around it. The variables' addresses are kept on
//! the stack and go through `x16`, which no block is given.
use jaic::ir::asm::{AsmInst, Built};
use jaic_asm::a64::{AddSub, Emit, Fpr, Gpr, Mem, Size, Width};
use jaic_isa::x64::block::Bank;

use super::lower::{A64Lower, REGS, S0};
use crate::func::cx::FuncCx;
use crate::reg::{PReg, RegSet};

/// The width of a variable's storage in its register.
fn width(bytes: u16) -> Width {
    match bytes {
        1 => Width::B1,
        2 => Width::B2,
        4 => Width::B4,
        8 => Width::B8,
        _ => Width::B16,
    }
}

impl<E: Emit> A64Lower<'_, E> {
    pub(super) fn asm_block(&mut self, cx: &mut FuncCx<'_>, asm: &AsmInst) {
        let Built::A64(block) = &asm.block.built else {
            unreachable!("sema refuses a block written for another processor");
        };

        if block.body.is_empty() {
            return;
        }

        let registers = block.slots.iter().map(|slot| {
            if slot.bank == Bank::Vec {
                PReg::float(slot.register)
            } else {
                PReg::int(slot.register)
            }
        });
        let allocated = |r: &PReg| REGS.allocatable.iter().any(|class| class.contains(r));
        let clobbered: Vec<PReg> = registers.clone().filter(allocated).collect();
        // `x19` to `x28` and the low halves of `v8` to `v15` are the caller's.
        let saved: Vec<(Bank, u8)> = block
            .slots
            .iter()
            .filter(|slot| match slot.bank {
                Bank::Vec => (8..16).contains(&slot.register),
                _ => (19..29).contains(&slot.register),
            })
            .map(|slot| (slot.bank, slot.register))
            .collect();

        cx.clobber(self, RegSet::of(&clobbered));

        let count = asm.args.len();
        // Fewer than 64 variables and 18 saved registers, so this fits an immediate.
        let used = (8 * (count + saved.len())).next_multiple_of(16) as u16;
        let at = |index: usize| Mem::offset(Gpr::SP, 8 * index as i32);

        self.e
            .add_sub_ri(AddSub::Sub, false, Size::X, Gpr::SP, Gpr::SP, used, false);

        for (nth, &(bank, register)) in saved.iter().enumerate() {
            if bank == Bank::Vec {
                self.e.fstore(Width::B8, Fpr(register), &at(count + nth));
            } else {
                self.e.store(Width::B8, Gpr(register), &at(count + nth));
            }
        }

        for (i, &arg) in asm.args.iter().enumerate() {
            cx.copy_to(self, arg, PReg::int(S0.0));
            self.e.store(Width::B8, S0, &at(i));
        }

        for (i, slot) in block.slots.iter().enumerate() {
            self.e.load(Width::B8, S0, &at(i));
            let from = Mem::offset(S0, 0);

            match slot.bank {
                Bank::Vec => {
                    self.e
                        .fload(width(slot.bytes.min(16)), Fpr(slot.register), &from);
                }
                _ if slot.signed && slot.bytes < 8 => {
                    self.e
                        .load_signed(width(slot.bytes), Size::X, Gpr(slot.register), &from);
                }
                _ => self
                    .e
                    .load(width(slot.bytes.min(8)), Gpr(slot.register), &from),
            }
        }

        let words: Vec<u32> = block.body.iter().map(|op| op.word).collect();

        self.e.verbatim(&words);

        for (i, slot) in block.slots.iter().enumerate() {
            if !slot.written {
                continue;
            }

            self.e.load(Width::B8, S0, &at(i));
            let to = Mem::offset(S0, 0);

            if slot.bank == Bank::Vec {
                self.e
                    .fstore(width(slot.bytes.min(16)), Fpr(slot.register), &to);
            } else {
                self.e
                    .store(width(slot.bytes.min(8)), Gpr(slot.register), &to);
            }
        }

        for (nth, &(bank, register)) in saved.iter().enumerate() {
            if bank == Bank::Vec {
                self.e.fload(Width::B8, Fpr(register), &at(count + nth));
            } else {
                self.e.load(Width::B8, Gpr(register), &at(count + nth));
            }
        }

        self.e
            .add_sub_ri(AddSub::Add, false, Size::X, Gpr::SP, Gpr::SP, used, false);
    }
}
