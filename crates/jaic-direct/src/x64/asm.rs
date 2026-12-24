//! `#asm` blocks (`Inst::Asm`): the block's variables go to the registers its bytes name, the
//! bytes are placed verbatim and the variables it writes are stored back.
//!
//! The registers the allocator hands out are clobbered, so it moves what lives there; the others
//! the block takes are saved around it. Each variable's address is pushed first, and a register
//! that holds a general-purpose slot is its own scratch while it loads.
use jaic::ir::asm::{AsmInst, Built};
use jaic_asm::Prec;
use jaic_asm::x64::{Alu, Emit, Gpr, Mem, Size, Xmm};
use jaic_isa::x64::block::{Bank, Block, Slot};

use super::lower::X64Lower;
use crate::func::cx::FuncCx;
use crate::reg::{PReg, RegSet};

const RAX: Gpr = Gpr(0);
const RSP: Gpr = Gpr(4);
const R11: Gpr = Gpr(11);

impl<E: Emit> X64Lower<'_, E> {
    /// The registers of the block that the calling convention wants back: the general-purpose
    /// and the vector ones.
    fn asm_saved(&self, block: &Block) -> (Vec<u8>, Vec<u8>) {
        let allocated = |r: PReg| self.regs.allocatable.iter().any(|class| class.contains(&r));
        let taken = |bank: Bank, register: u8| {
            block
                .slots
                .iter()
                .filter(|s| s.bank != Bank::Gpr || s.context.is_none())
                .any(|s| (s.bank == Bank::Gpr) == (bank == Bank::Gpr) && s.register == register)
                || bank == Bank::Gpr && block.context_register == Some(register)
        };
        // r12 to r15 everywhere; rsi, rdi and xmm6 to xmm15 on Windows too. Those the allocator
        // hands out are saved by the prologue when used. rbx is preserved too but not listed: the
        // planner never gives it to a variable, and `cpuid`'s exchange puts it back.
        let general = [6u8, 7, 12, 13, 14, 15]
            .into_iter()
            .filter(|&r| (self.windows || r >= 12) && taken(Bank::Gpr, r))
            .filter(|&r| !allocated(PReg::int(r)))
            .collect();
        let vector = (6u8..16)
            .filter(|&r| self.windows && taken(Bank::Vec, r) && !allocated(PReg::float(r)))
            .collect();

        (general, vector)
    }

    pub(super) fn asm_block(&mut self, cx: &mut FuncCx<'_>, asm: &AsmInst) {
        let Built::X64(block) = &asm.block.built else {
            unreachable!("sema refuses a block written for another processor");
        };
        let bytes = jaic_asm::x64::block::bytes(block, false);

        if bytes.is_empty() {
            return;
        }

        let mut clobbered = vec![PReg::int(0)];

        for slot in &block.slots {
            // An input the block reads from its context has no register.
            if slot.bank == Bank::Gpr && slot.context.is_some() {
                continue;
            }

            clobbered.push(if slot.bank == Bank::Gpr {
                PReg::int(slot.register)
            } else {
                PReg::float(slot.register)
            });
        }

        clobbered.extend(block.context_register.map(PReg::int));
        clobbered.retain(|r| self.regs.allocatable.iter().any(|class| class.contains(r)));
        cx.clobber(self, RegSet::of(&clobbered));

        let (general, vector) = self.asm_saved(block);

        for &r in &general {
            self.e.push(Gpr(r));
        }

        for &r in &vector {
            self.e.alu_ri(Alu::Sub, Size::B8, RSP, 16);
            self.e.movdqu_mr(&Mem::base(RSP, 0), Xmm(r));
        }

        let count = asm.args.len();

        for &arg in &asm.args {
            cx.copy_to(self, arg, PReg::int(0));
            self.e.push(RAX);
        }

        // The context sits below the addresses.
        let context = block.context_size.next_multiple_of(16);

        if context != 0 {
            self.e.alu_ri(Alu::Sub, Size::B8, RSP, context as i32);
        }

        let address = |i: usize, below: usize| {
            Mem::base(RSP, (context as usize + below + 8 * (count - 1 - i)) as i32)
        };

        for (i, slot) in block.slots.iter().enumerate() {
            let Some(offset) = slot.context else {
                continue;
            };
            let have = slot.bytes.min(64);

            for k in (0..64).step_by(8) {
                self.e
                    .mov_mi(Size::B8, &Mem::base(RSP, offset as i32 + k), 0);
            }

            self.e.mov_rm(Size::B8, RAX, &address(i, 0));
            self.asm_copy(RAX, 0, RSP, offset as i32, have);
        }

        for (i, slot) in block.slots.iter().enumerate() {
            if slot.context.is_some() || slot.bank == Bank::Gpr {
                continue;
            }

            self.e.mov_rm(Size::B8, RAX, &address(i, 0));
            let register = Xmm(slot.register);
            let from = Mem::base(RAX, 0);

            match slot.bytes {
                4 => self.e.fmov_rm(Prec::F32, register, &from),
                8 => self.e.fmov_rm(Prec::F64, register, &from),
                _ => self.e.movdqu_rm(register, &from),
            }
        }

        if let Some(register) = block.context_register {
            self.e.lea(Gpr(register), &Mem::base(RSP, 0));
        }

        for (i, slot) in block.slots.iter().enumerate() {
            if slot.context.is_some() || slot.bank != Bank::Gpr {
                continue;
            }

            let register = Gpr(slot.register);

            self.e.mov_rm(Size::B8, register, &address(i, 0));
            self.asm_load_gpr(slot, register);
        }

        self.e.verbatim(&bytes);

        // Keep the general-purpose results on the stack, which frees their registers.
        let results: Vec<(usize, &Slot)> = block
            .slots
            .iter()
            .enumerate()
            .filter(|(_, s)| s.written && s.context.is_none() && s.bank == Bank::Gpr)
            .collect();

        for &(_, slot) in &results {
            self.e.push(Gpr(slot.register));
        }

        let pushed = 8 * results.len();

        for (nth, &(i, slot)) in results.iter().enumerate() {
            self.e.mov_rm(Size::B8, RAX, &address(i, pushed));
            self.e.mov_rm(
                Size::B8,
                R11,
                &Mem::base(RSP, 8 * (results.len() - 1 - nth) as i32),
            );

            let width = slot.width.min(slot.bytes);
            let size = match width {
                1 => Size::B1,
                2 => Size::B2,
                4 => Size::B4,
                _ => Size::B8,
            };

            self.e.mov_mr(size, &Mem::base(RAX, 0), R11);
            self.asm_clear(slot, width);
        }

        for (i, slot) in block.slots.iter().enumerate() {
            if !slot.written || (slot.context.is_none() && slot.bank == Bank::Gpr) {
                continue;
            }

            self.e.mov_rm(Size::B8, RAX, &address(i, pushed));
            let width = slot.width.min(slot.bytes);
            let to = Mem::base(RAX, 0);

            match slot.context {
                Some(offset) => {
                    self.asm_copy(RSP, offset as i32 + pushed as i32, RAX, 0, width);
                }
                None => match width {
                    4 => self.e.fmov_mr(Prec::F32, &to, Xmm(slot.register)),
                    8 => self.e.fmov_mr(Prec::F64, &to, Xmm(slot.register)),
                    _ => self.e.movdqu_mr(&to, Xmm(slot.register)),
                },
            }

            self.asm_clear(slot, width);
        }

        let used = context as usize + pushed + 8 * count;

        if used != 0 {
            self.e.alu_ri(Alu::Add, Size::B8, RSP, used as i32);
        }

        for &r in vector.iter().rev() {
            self.e.movdqu_rm(Xmm(r), &Mem::base(RSP, 0));
            self.e.alu_ri(Alu::Add, Size::B8, RSP, 16);
        }

        for &r in general.iter().rev() {
            self.e.pop(Gpr(r));
        }
    }

    /// Extends the variable at the address in `register` into the register itself.
    fn asm_load_gpr(&mut self, slot: &Slot, register: Gpr) {
        let from = Mem::base(register, 0);

        match (slot.bytes, slot.signed) {
            (1, false) => self.e.movzx_rm(Size::B1, register, &from),
            (2, false) => self.e.movzx_rm(Size::B2, register, &from),
            (1, true) => self.e.movsx_rm(Size::B1, Size::B8, register, &from),
            (2, true) => self.e.movsx_rm(Size::B2, Size::B8, register, &from),
            (4, true) => self.e.movsx_rm(Size::B4, Size::B8, register, &from),
            (4, false) => self.e.mov_rm(Size::B4, register, &from),
            _ => self.e.mov_rm(Size::B8, register, &from),
        }
    }

    /// Copies `count` bytes (a multiple of 4, or less than 4) through `r11`.
    fn asm_copy(&mut self, from: Gpr, from_offset: i32, to: Gpr, to_offset: i32, count: u16) {
        let mut done = 0;

        for (size, step) in [(Size::B8, 8), (Size::B4, 4), (Size::B2, 2), (Size::B1, 1)] {
            while count - done >= step {
                let at = i32::from(done);

                self.e.mov_rm(size, R11, &Mem::base(from, from_offset + at));
                self.e.mov_mr(size, &Mem::base(to, to_offset + at), R11);
                done += step;
            }
        }
    }

    /// Clears what the variable at `rax` holds past `width`, where the write does.
    fn asm_clear(&mut self, slot: &Slot, width: u16) {
        if !slot.clears_above {
            return;
        }

        let mut at = width;

        for (size, step) in [(Size::B1, 1), (Size::B2, 2), (Size::B4, 4), (Size::B8, 8)] {
            if !at.is_multiple_of(step * 2) && slot.bytes - at >= step {
                self.e.mov_mi(size, &Mem::base(RAX, i32::from(at)), 0);
                at += step;
            }
        }

        while slot.bytes > at {
            let (size, step) = match slot.bytes - at {
                8.. => (Size::B8, 8),
                4.. => (Size::B4, 4),
                2.. => (Size::B2, 2),
                _ => (Size::B1, 1),
            };

            self.e.mov_mi(size, &Mem::base(RAX, i32::from(at)), 0);
            at += step;
        }
    }
}
