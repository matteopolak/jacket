//! What the x86 evaluator touches in memory, and as how many steps.
use jaic_isa::x64::{Address, Insn, Operand, State, named, run};
use jaic_isa::{Fault, Memory};

const BASE: u64 = 0x1000;

/// 64 bytes at [`BASE`]; another thread may write between a load and an update.
struct Ram {
    bytes: [u8; 64],
    interfere: u32,
}

impl Ram {
    fn range(&self, address: u64, length: usize) -> Result<std::ops::Range<usize>, Fault> {
        usize::try_from(address.wrapping_sub(BASE))
            .ok()
            .filter(|&at| at + length <= self.bytes.len())
            .map(|at| at..at + length)
            .ok_or(Fault::Memory(address))
    }
}

impl Memory for Ram {
    fn load(&mut self, address: u64, bytes: &mut [u8]) -> Result<(), Fault> {
        let range = self.range(address, bytes.len())?;

        bytes.copy_from_slice(&self.bytes[range]);
        Ok(())
    }

    fn store(&mut self, address: u64, bytes: &[u8]) -> Result<(), Fault> {
        let range = self.range(address, bytes.len())?;

        self.bytes[range].copy_from_slice(bytes);
        Ok(())
    }

    fn update(
        &mut self,
        address: u64,
        length: usize,
        change: &mut dyn FnMut(&mut [u8]),
    ) -> Result<(), Fault> {
        let range = self.range(address, length)?;

        if self.interfere > 0 {
            self.interfere -= 1;
            self.bytes[range.start] += 100;
        }

        change(&mut self.bytes[range]);
        Ok(())
    }
}

/// Runs `name` with its memory operand at `rax`, which holds `address`.
fn execute(
    ram: &mut Ram,
    name: &str,
    operands: &[Operand],
    size: u16,
    mask: Option<u64>,
    address: u64,
) -> (Result<(), Fault>, u64) {
    let instruction = named(name).unwrap();
    let length = if mask.is_some() {
        64
    } else {
        16
    };
    let enc = instruction
        .encodings()
        .find(|e| e.space == jaic_isa::x64::Space::Evex || mask.is_none())
        .unwrap();
    let insn = Insn {
        instruction,
        enc,
        operands,
        size,
        length,
        mask: mask.map(|_| (1, false)),
        broadcast: false,
        round: None,
    };
    let mut state = State::new(ram);

    state.gpr[0] = address;
    state.gpr[1] = 1;
    state.mask[1] = mask.unwrap_or(0);
    state.vector[0] = [7; 64];

    let outcome = run(&insn, &mut state);
    let register = state.gpr[1];

    (outcome, register)
}

const AT_RAX: Operand = Operand::Mem(Address {
    base: Some(0),
    index: None,
    disp: 0,
    rip: false,
});

#[test]
fn a_masked_store_and_load_leave_unselected_lanes_alone() {
    let mut ram = Ram {
        bytes: [0; 64],
        interfere: 0,
    };
    // Four of sixteen lanes are inside memory.
    let end = BASE + 64 - 16;
    let store = [AT_RAX, Operand::Vec(0)];
    let load = [Operand::Vec(0), AT_RAX];

    for operands in [store, load] {
        let (inside, _) = execute(&mut ram, "vmovdqu32", &operands, 4, Some(0b1010), end);
        let (outside, _) = execute(&mut ram, "vmovdqu32", &operands, 4, Some(0b1_0000), end);

        assert_eq!(inside, Ok(()));
        assert_eq!(outside, Err(Fault::Memory(end + 16)));
    }

    assert_eq!(
        &ram.bytes[48..],
        [0, 0, 0, 0, 7, 7, 7, 7, 0, 0, 0, 0, 7, 7, 7, 7]
    );
}

#[test]
fn lock_and_xchg_start_again_when_memory_changes_under_them() {
    for name in ["lock_add", "xchg", "lock_xadd"] {
        let mut ram = Ram {
            bytes: [0; 64],
            interfere: 1,
        };
        let (outcome, register) =
            execute(&mut ram, name, &[AT_RAX, Operand::Gpr(1)], 4, None, BASE);

        assert_eq!(outcome, Ok(()), "{name}");

        match name {
            // The other thread's 100 is kept, or handed back.
            "lock_add" => assert_eq!((ram.bytes[0], register), (101, 1)),
            "xchg" => assert_eq!((ram.bytes[0], register), (1, 100)),
            _ => assert_eq!((ram.bytes[0], register), (101, 100)),
        }
    }
}

#[test]
fn an_aligned_move_faults_on_an_unaligned_address() {
    let mut ram = Ram {
        bytes: [0; 64],
        interfere: 0,
    };
    let load = [Operand::Vec(0), AT_RAX];

    for name in ["movaps", "movdqa"] {
        let (outcome, _) = execute(&mut ram, name, &load, 4, None, BASE + 8);

        assert_eq!(outcome, Err(Fault::Unaligned(BASE + 8)), "{name}");
    }

    let (outcome, _) = execute(&mut ram, "movdqu", &load, 4, None, BASE + 8);

    assert_eq!(outcome, Ok(()));
}
