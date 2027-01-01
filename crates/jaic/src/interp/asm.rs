//! `#asm` blocks: each instruction is computed from the table in `jaic-isa`, never run.
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, AtomicU16, AtomicU32, AtomicU64, Ordering};

use jaic_asm::a64::block as a64;
use jaic_isa::a64 as arm;
use jaic_isa::x64::block::{Bank, Op};
use jaic_isa::x64::{Fault, Memory, Op as Core, Operand, Sem, State, XOp};

use super::code::Values;
use super::{Interp, Res, Trap, host_insts, native, processor};
use crate::ir::Val;
use crate::ir::asm::{AsmInst, Built};
use crate::program_memory::HostAddr;

/// `lock` on what no host atomic holds: 16 bytes, and unaligned operands.
static WIDE_LOCK: Mutex<()> = Mutex::new(());

/// The program's memory as the evaluator reads and writes it.
struct BlockMemory<'i> {
    interp: &'i mut Interp,
    /// The first access the program may not make, for its own message.
    refused: Option<Trap>,
}

impl BlockMemory<'_> {
    /// Refuses the null page.
    fn check(&mut self, address: u64) -> Result<(), Fault> {
        if address < 4096 {
            return Err(Fault::Memory(address));
        }

        Ok(())
    }

    fn refuse(&mut self, address: u64) -> impl FnOnce(Trap) -> Fault + '_ {
        move |trap| {
            self.refused = Some(trap);
            Fault::Memory(address)
        }
    }

    /// The host address of `length` bytes that may be read and changed in place: an atomic
    /// update cannot go through a fault-safe copy, so the pages are asked about first.
    fn updatable(&mut self, address: u64, length: usize) -> Result<HostAddr, Fault> {
        self.check(address)?;
        self.interp
            .check_writable(address, length)
            .map_err(self.refuse(address))?;

        let host = self.interp.host_addr(address);

        if !self.interp.probe.accessible(host, length, true) {
            let trap = Trap::unwritable(address, length).at(self.interp.loc);

            return Err(self.refuse(address)(trap));
        }

        Ok(host)
    }
}

impl Memory for BlockMemory<'_> {
    /// A sandbox answers for itself; only a host with native linking reaches the system.
    fn system_call(&mut self, args: &[u64; 7]) -> Option<u64> {
        // It may release or protect memory found accessible, as a foreign call may.
        super::probe::invalidate();

        if self.interp.host.native_linking() {
            return None;
        }

        let (access, addresses, layout) = (
            self.interp.memory,
            self.interp.addresses,
            self.interp.layout,
        );
        let host = &mut self.interp.host;

        // The sandbox answers as its libc stand-ins do, on the program's memory.
        Some(super::sandbox::guest::with_memory(
            access,
            addresses,
            layout,
            || host.sandbox_syscall(args),
        ))
    }

    fn load(&mut self, address: u64, bytes: &mut [u8]) -> Result<(), Fault> {
        self.check(address)?;

        if self.interp.near_note(address, bytes.len() as u64) {
            self.interp.note_read(address, bytes.len() as u64);
        }

        let loaded = self.interp.load_operand(address, bytes);

        loaded.map_err(self.refuse(address))
    }

    fn store(&mut self, address: u64, bytes: &[u8]) -> Result<(), Fault> {
        self.check(address)?;

        let stored = self.interp.store_operand(address, bytes);

        stored.map_err(self.refuse(address))
    }

    #[allow(
        clippy::disallowed_methods,
        reason = "host memory, in the host's own byte order"
    )]
    fn update(
        &mut self,
        address: u64,
        length: usize,
        change: &mut dyn FnMut(&mut [u8]),
    ) -> Result<(), Fault> {
        let host = self.updatable(address, length)?;
        let memory = self.interp.memory();

        macro_rules! atomic {
            ($atomic:ty, $scalar:ty) => {{
                let cell = memory.atomic::<$atomic>(host);
                let mut current = cell.load(Ordering::SeqCst);

                loop {
                    // The bytes in memory order, whatever the host's.
                    let mut bytes = current.to_ne_bytes();

                    change(&mut bytes);

                    match cell.compare_exchange(
                        current,
                        <$scalar>::from_ne_bytes(bytes),
                        Ordering::SeqCst,
                        Ordering::SeqCst,
                    ) {
                        Ok(_) => break,
                        Err(seen) => current = seen,
                    }
                }
            }};
        }

        match length {
            _ if !host.0.is_multiple_of(length as u64) => {
                let _held = WIDE_LOCK.lock();
                let mut bytes = [0; 16];

                memory.read(host, &mut bytes[..length]);
                change(&mut bytes[..length]);
                memory.write(host, &bytes[..length]);
            }
            1 => atomic!(AtomicU8, u8),
            2 => atomic!(AtomicU16, u16),
            4 => atomic!(AtomicU32, u32),
            8 => atomic!(AtomicU64, u64),
            _ => {
                let _held = WIDE_LOCK.lock();
                let mut bytes = [0; 16];

                memory.read(host, &mut bytes[..length]);
                change(&mut bytes[..length]);
                memory.write(host, &bytes[..length]);
            }
        }

        Ok(())
    }
}

/// What `cpuid` and `xgetbv` describe, and why an instruction failed.
struct Machine {
    /// The processor `cpuid` and `xgetbv` describe, unless they ask the real one.
    described: Option<processor::Processor>,
    failed: Option<Trap>,
}

impl Machine {
    /// An instruction whose result only a processor or the system has.
    fn run(&mut self, op: &Op, state: &mut State<'_>) -> Result<(), Fault> {
        self.answer(op, state).map_err(|trap| {
            self.failed = Some(trap);
            Fault::Host
        })
    }

    fn answer(&mut self, op: &Op, state: &mut State<'_>) -> Res<()> {
        const RAX: usize = 0;
        const RCX: usize = 1;
        const RDX: usize = 2;
        const RBX: usize = 3;

        match op.instruction.sem() {
            Sem::Core(Core::Cpuid) => {
                let (leaf, subleaf) = (state.gpr[RAX] as u32, state.gpr[RCX] as u32);
                let [eax, ebx, ecx, edx] = match &self.described {
                    Some(processor) => processor.cpuid(leaf, subleaf),
                    None => host_insts::cpuid(leaf, subleaf)?,
                };

                state.gpr[RAX] = eax;
                state.gpr[RBX] = ebx;
                state.gpr[RCX] = ecx;
                state.gpr[RDX] = edx;
            }
            Sem::Core(which @ (Core::Rdtsc | Core::Rdtscp)) => {
                let aux = which == Core::Rdtscp;
                let (stamp, processor) = host_insts::timestamp(aux);

                state.gpr[RAX] = stamp & 0xffff_ffff;
                state.gpr[RDX] = stamp >> 32;

                if aux {
                    state.gpr[RCX] = processor;
                }
            }
            Sem::Core(which @ (Core::Rdrand | Core::Rdseed)) => {
                let (value, carry) = host_insts::random(which == Core::Rdseed, op.size);
                let Some(&Operand::Gpr(register)) = op.operands.first() else {
                    return Err(Trap::new("`rdrand` writes a register"));
                };

                // A 16-bit result keeps the rest of the register.
                let held = &mut state.gpr[usize::from(register)];

                *held = if op.size == 2 {
                    *held & !0xffff | value & 0xffff
                } else {
                    value
                };
                state.flags.0 = carry;
            }
            Sem::Scalar(XOp::Xgetbv) => {
                let index = state.gpr[RCX] as u32;
                let (high, low) = match &self.described {
                    Some(processor) => processor.xgetbv(index)?,
                    None => host_insts::xgetbv(index)?,
                };

                state.gpr[RDX] = high;
                state.gpr[RAX] = low;
            }
            Sem::Core(Core::Syscall) => {
                let args = [0, 7, 6, 2, 10, 8, 9].map(|r| state.gpr[r]);
                let result = state
                    .memory
                    .system_call(&args)
                    .or_else(|| native::syscall(&args).map(|value| value as u64));
                let Some(value) = result else {
                    return Err(Trap::new(
                        "a `syscall` runs only on a Linux x86-64 host (compile-time execution here cannot make system calls)",
                    ));
                };

                state.gpr[RAX] = value;
            }
            Sem::Core(Core::Int3) | Sem::Scalar(XOp::Int) => {
                return Err(Trap::new("`int` in #asm stopped the program"));
            }
            _ => {
                return Err(Trap::new(format!(
                    "`{}` cannot run here",
                    op.instruction.name
                )));
            }
        }

        Ok(())
    }
}

impl Interp {
    /// Runs a block over the variables at the addresses in `args`.
    pub(super) fn asm(&mut self, asm: &AsmInst, vals: &Values<'_>) -> Res<()> {
        let address = |v: &Val| vals[v.0 as usize];

        match &asm.block.built {
            Built::X64(built) => {
                let mut values = self.asm_read(asm, vals, built.slots.iter().map(|s| s.bytes));

                if built.effects {
                    self.effects += 1;
                }

                let mut machine = Machine {
                    described: self.described.clone().filter(|_| self.compile_time),
                    failed: None,
                };
                let mut memory = BlockMemory {
                    interp: self,
                    refused: None,
                };
                let result = built.run(&mut values, &mut memory, &mut |op, state| {
                    machine.run(op, state)
                });

                if let Err(fault) = result {
                    let trap = memory.refused.or(machine.failed);

                    return self.asm_fault(fault, trap);
                }

                for ((slot, arg), value) in built.slots.iter().zip(&asm.args).zip(&values) {
                    if slot.written {
                        self.asm_write(address(arg), slot.bytes, value)?;
                    }
                }

                self.asm_pause(
                    built
                        .body
                        .iter()
                        .any(|op| op.instruction.sem() == Sem::Core(Core::Pause)),
                );
            }
            Built::A64(built) => self.asm_arm64(asm, built, vals)?,
        }

        Ok(())
    }

    /// An arm64 block: its variables in the registers the plan gave them.
    #[allow(
        clippy::disallowed_methods,
        reason = "an arm64 program's variables are little-endian, as its registers are"
    )]
    fn asm_arm64(&mut self, asm: &AsmInst, built: &a64::Block, vals: &Values<'_>) -> Res<()> {
        let values = self.asm_read(asm, vals, built.slots.iter().map(|s| s.bytes));

        if built.effects {
            self.effects += 1;
        }

        let mut memory = BlockMemory {
            interp: self,
            refused: None,
        };
        let mut state = arm::State::new(&mut memory);

        for (slot, value) in built.slots.iter().zip(&values) {
            let register = usize::from(slot.register);

            if slot.bank == Bank::Vec {
                let length = usize::from(slot.bytes).min(16);

                state.vector[register][..length].copy_from_slice(&value[..length]);
            } else {
                let length = usize::from(slot.bytes).min(8);
                let negative = slot.signed && length > 0 && value[length - 1] & 0x80 != 0;
                let mut bytes = [if negative {
                    0xff
                } else {
                    0
                }; 8];

                bytes[..length].copy_from_slice(&value[..length]);
                state.gpr[register] = u64::from_le_bytes(bytes);
            }
        }

        let result = built
            .body
            .iter()
            .try_for_each(|op| arm::run(&op.insn(), &mut state));
        // The registers, before `state` gives up its hold on memory.
        let (gpr, vector) = (state.gpr, state.vector);

        if let Err(fault) = result {
            let trap = memory.refused;

            return self.asm_fault(fault, trap);
        }

        for (slot, arg) in built.slots.iter().zip(&asm.args) {
            if !slot.written {
                continue;
            }

            let register = usize::from(slot.register);
            let mut value = [0; 64];

            if slot.bank == Bank::Vec {
                value[..16].copy_from_slice(&vector[register]);
            } else {
                value[..8].copy_from_slice(&gpr[register].to_le_bytes());
            }

            // A declared vector register holds 64 bytes, of which arm64 has 16.
            let bytes = if slot.bank == Bank::Vec {
                slot.bytes.min(16)
            } else {
                slot.bytes.min(8)
            };

            self.asm_write(vals[arg.0 as usize], bytes, &value)?;
        }

        self.asm_pause(built.body.iter().any(|op| op.instruction.name == "yield"));
        Ok(())
    }

    /// The bytes of each variable.
    fn asm_read(
        &mut self,
        asm: &AsmInst,
        vals: &Values<'_>,
        lengths: impl Iterator<Item = u16>,
    ) -> Vec<[u8; 64]> {
        lengths
            .zip(&asm.args)
            .map(|(bytes, arg)| {
                let mut value = [0; 64];
                let host = self.host_addr(vals[arg.0 as usize]);

                self.memory()
                    .read(host, &mut value[..usize::from(bytes).min(64)]);
                value
            })
            .collect()
    }

    fn asm_write(&mut self, to: u64, bytes: u16, value: &[u8; 64]) -> Res<()> {
        let length = usize::from(bytes).min(64);

        self.check_writable(to, length)?;

        let host = self.host_addr(to);

        self.memory().write(host, &value[..length]);
        Ok(())
    }

    /// What stopped a block: `trap` when memory or the machine said why.
    fn asm_fault(&mut self, fault: Fault, trap: Option<Trap>) -> Res<()> {
        if let Some(trap) = trap {
            return Err(trap);
        }

        match fault {
            Fault::Divide => self.trap("#asm division by zero, or a quotient too wide"),
            Fault::Memory(at) if at < 4096 => {
                self.null_trap("#asm memory operand through a null pointer")
            }
            Fault::Memory(at) => self.trap(format!("#asm cannot access memory at {at:#x}")),
            Fault::Unaligned(at) => self.trap(format!(
                "#asm instruction needs an aligned address, and {at:#x} is not"
            )),
            Fault::Host => self.trap("#asm instruction needs the processor"),
            Fault::Unsupported(what) => self.trap(format!("#asm cannot compute {what}")),
        }
    }

    /// A thread spinning on `pause` or `yield` gives way to the one it waits for.
    fn asm_pause(&mut self, pauses: bool) {
        if pauses && self.multi && self.host.cooperative_threads() {
            self.inline_poll();
        }
    }
}
