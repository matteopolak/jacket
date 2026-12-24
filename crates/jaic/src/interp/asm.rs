//! `#asm` blocks: each instruction is computed from the table in `jaic-isa`, never run.
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, AtomicU16, AtomicU32, AtomicU64, Ordering};

use jaic_isa::x64::block::Op;
use jaic_isa::x64::{Fault, Memory, Op as Core, Operand, Sem, State, XOp};

use super::{Interp, Res, Trap, host_insts, native};
use crate::ir::Val;
use crate::ir::asm::AsmInst;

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
    fn updatable(&mut self, address: u64, length: usize) -> Result<u64, Fault> {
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
            _ if !host.is_multiple_of(length as u64) => {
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

/// Whether a `syscall` may be made, and why one failed.
struct Machine {
    sandboxed: bool,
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
                let [eax, ebx, ecx, edx] =
                    host_insts::cpuid(state.gpr[RAX] as u32, state.gpr[RCX] as u32)?;

                state.gpr[RAX] = eax;
                state.gpr[RBX] = ebx;
                state.gpr[RCX] = ecx;
                state.gpr[RDX] = edx;
            }
            Sem::Core(which @ (Core::Rdtsc | Core::Rdtscp)) => {
                let aux = which == Core::Rdtscp;
                let (stamp, processor) = host_insts::timestamp(aux)?;

                state.gpr[RAX] = stamp & 0xffff_ffff;
                state.gpr[RDX] = stamp >> 32;

                if aux {
                    state.gpr[RCX] = processor;
                }
            }
            Sem::Core(which @ (Core::Rdrand | Core::Rdseed)) => {
                let (value, carry) = host_insts::random(which == Core::Rdseed, op.size)?;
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
                let (high, low) = host_insts::xgetbv(state.gpr[RCX] as u32)?;

                state.gpr[RDX] = high;
                state.gpr[RAX] = low;
            }
            Sem::Core(Core::Syscall) => {
                let args = [0, 7, 6, 2, 10, 8, 9].map(|r| state.gpr[r]);

                // The sandbox makes only system calls that map or release memory.
                let allowed = !self.sandboxed || native::memory_only_syscall(&args);
                let result = allowed.then(|| native::syscall(&args)).flatten();

                state.gpr[RAX] = match result {
                    Some(value) => value as u64,
                    None if self.sandboxed => u64::MAX,
                    None => {
                        return Err(Trap::new(
                            "a `syscall` runs only on a Linux x86-64 host (compile-time execution here cannot make system calls)",
                        ));
                    }
                };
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
    pub(super) fn asm(&mut self, asm: &AsmInst, vals: &[u64]) -> Res<()> {
        let built = &asm.block.built;
        let address = |v: &Val| vals[v.0 as usize];
        let mut values = vec![[0u8; 64]; built.slots.len()];

        for ((slot, arg), value) in built.slots.iter().zip(&asm.args).zip(&mut values) {
            let length = usize::from(slot.bytes).min(64);
            let host = self.host_addr(address(arg));

            self.memory().read(host, &mut value[..length]);
        }

        if built.effects {
            self.effects += 1;
        }

        let mut machine = Machine {
            sandboxed: !self.host.native_linking(),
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
            if let Some(trap) = memory.refused.or(machine.failed) {
                return Err(trap);
            }

            return match fault {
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
            };
        }

        for ((slot, arg), value) in built.slots.iter().zip(&asm.args).zip(&values) {
            if !slot.written {
                continue;
            }

            let length = usize::from(slot.bytes).min(64);
            let to = address(arg);

            self.check_writable(to, length)?;

            let host = self.host_addr(to);

            self.memory().write(host, &value[..length]);
        }

        // A thread spinning on `pause` yields to the one it waits for.
        let pauses = built
            .body
            .iter()
            .any(|op| op.instruction.sem() == Sem::Core(Core::Pause));

        if pauses && self.multi && self.host.cooperative_threads() {
            self.inline_poll();
        }

        Ok(())
    }
}
