//! Running a built block on the variables' values, for compile time and the interpreter.
#![allow(
    clippy::disallowed_methods,
    reason = "x86 registers are little-endian on every host"
)]
use super::{Bank, Block, Op, Slot};
use crate::x64::{Fault, Flags, Memory, State, run};

impl Slot {
    /// The variable's value in its register, from the bytes of its storage.
    fn loaded(&self, value: &[u8; 64]) -> [u8; 64] {
        let have = usize::from(self.bytes).min(64);
        let mut out = [0; 64];

        out[..have].copy_from_slice(&value[..have]);

        if self.bank == Bank::Gpr && self.signed && have < 8 && value[have - 1] & 0x80 != 0 {
            out[have..8].fill(0xff);
        }

        out
    }

    /// Stores what the register holds back into the variable's storage.
    fn stored(&self, register: &[u8], value: &mut [u8; 64]) {
        if !self.written {
            return;
        }

        let have = usize::from(self.bytes).min(64);
        let width = usize::from(self.width).min(have);

        value[..width].copy_from_slice(&register[..width]);

        if self.clears_above && have > width {
            value[width..have].fill(0);
        }
    }
}

impl Block {
    /// Runs the block on the variables' storage, one entry for each slot. `host` supplies the
    /// instructions whose result is the machine's (`cpuid`, `rdtsc`, `syscall`).
    ///
    /// # Errors
    /// The first fault; the variables are then left as they were.
    pub fn run(
        &self,
        values: &mut [[u8; 64]],
        memory: &mut dyn Memory,
        host: &mut dyn FnMut(&Op, &mut State<'_>) -> Result<(), Fault>,
    ) -> Result<(), Fault> {
        // The general-purpose inputs that stayed in the context are read from a copy of it.
        let mut context = vec![0; self.context_size as usize];

        for (slot, value) in self.slots.iter().zip(values.iter()) {
            if let (Bank::Gpr, Some(offset)) = (slot.bank, slot.context) {
                let offset = offset as usize;

                context[offset..offset + 8].copy_from_slice(&slot.loaded(value)[..8]);
            }
        }

        let mut memory = WithContext {
            memory,
            context,
        };
        let mut state = State {
            gpr: [0; 16],
            vector: [[0; 64]; 32],
            mmx: [[0; 8]; 8],
            mask: [0; 8],
            flags: Flags::default(),
            mxcsr: 0x1f80,
            memory: &mut memory,
        };

        if let Some(register) = self.context_register {
            state.gpr[usize::from(register)] = CONTEXT;
        }

        for (slot, value) in self.slots.iter().zip(values.iter()) {
            if slot.bank == Bank::Gpr && slot.context.is_some() {
                continue;
            }

            let loaded = slot.loaded(value);
            let low = || u64::from_le_bytes(*loaded.first_chunk().unwrap_or(&[0; 8]));
            let register = usize::from(slot.register);

            match slot.bank {
                Bank::Gpr => state.gpr[register] = low(),
                Bank::Vec => state.vector[register] = loaded,
                Bank::Mmx => state.mmx[register] = low().to_le_bytes(),
                Bank::Mask => state.mask[register] = low(),
            }
        }

        for op in &self.body {
            match run(&op.insn(), &mut state) {
                Err(Fault::Host) => host(op, &mut state)?,
                other => other?,
            }
        }

        for (slot, value) in self.slots.iter().zip(values.iter_mut()) {
            let register = usize::from(slot.register);

            match slot.bank {
                Bank::Gpr => slot.stored(&state.gpr[register].to_le_bytes(), value),
                Bank::Vec => slot.stored(&state.vector[register], value),
                Bank::Mmx => slot.stored(&state.mmx[register], value),
                Bank::Mask => slot.stored(&state.mask[register].to_le_bytes(), value),
            }
        }

        Ok(())
    }
}

/// Where [`Block::run`] shows the context: an address no program has.
const CONTEXT: u64 = 0xffff_0000_0000_0000;

/// The program's memory, with the block's context at [`CONTEXT`].
struct WithContext<'m> {
    memory: &'m mut dyn Memory,
    context: Vec<u8>,
}

impl Memory for WithContext<'_> {
    fn system_call(&mut self, args: &[u64; 7]) -> Option<u64> {
        self.memory.system_call(args)
    }

    fn load(&mut self, address: u64, bytes: &mut [u8]) -> Result<(), Fault> {
        let from = address
            .checked_sub(CONTEXT)
            .and_then(|at| usize::try_from(at).ok())
            .and_then(|at| self.context.get(at..at.checked_add(bytes.len())?));

        match from {
            Some(from) => {
                bytes.copy_from_slice(from);
                Ok(())
            }
            None => self.memory.load(address, bytes),
        }
    }

    fn store(&mut self, address: u64, bytes: &[u8]) -> Result<(), Fault> {
        self.memory.store(address, bytes)
    }

    fn update(
        &mut self,
        address: u64,
        length: usize,
        change: &mut dyn FnMut(&mut [u8]),
    ) -> Result<(), Fault> {
        self.memory.update(address, length, change)
    }
}
