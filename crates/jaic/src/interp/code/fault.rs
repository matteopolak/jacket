//! Which op an access that faulted belongs to.
//!
//! Nothing notes where a load or store runs, which would cost every one of them. The op is found
//! again when one faults: it has changed nothing yet, so the registers its address comes from
//! still hold it.
use super::super::Interp;
use super::super::addresses::AddressMap;
use super::super::guard::Fault;
use super::op::{Code, Op};
use crate::ir::{Ty, WideIntOp};
use crate::program_memory::Registers;

/// An access of an op, at a program address.
#[derive(Clone, Copy)]
struct Access {
    address: u64,
    bytes: u64,
    write: bool,
}

/// Where a fault happened, and what the op there was doing.
pub(in crate::interp) struct Faulted {
    pub loc: Option<(u32, u32, u32)>,
    pub address: u64,
    pub write: bool,
}

impl Interp {
    /// The access of `code`, whose frame is the innermost one and has its registers at `regs`,
    /// that `fault` is of. `None` when it was not one of its own ops' (a call or an instruction
    /// run from the IR notes its location before it starts).
    pub(in crate::interp) fn faulted_access(
        &self,
        code: &Code,
        regs: Registers,
        fault: &Fault,
    ) -> Option<Faulted> {
        let found = |op: usize| {
            accesses(&code.ops[op], code, regs, self.addresses())
                .into_iter()
                .flatten()
                .find(|access| self.is_fault_of(access, fault))
                .map(|access| Faulted {
                    loc: code.loc_at(op),
                    address: access.address,
                    write: access.write,
                })
        };
        // Several ops may have the address in their registers. The dispatch loop's cursor points
        // at the one that ran, and an optimized build keeps it in a machine register.
        let mut running = false;

        for &value in &fault.registers {
            let Some(op) = code.op_at(value) else {
                continue;
            };

            running |= matches!(code.ops[op], Op::Ir { .. });

            if let Some(faulted) = found(op) {
                return Some(faulted);
            }
        }

        if running {
            return None;
        }

        // Without it, the first one: an earlier access to the address would have faulted.
        (0..code.ops.len()).find_map(found)
    }

    fn is_fault_of(&self, access: &Access, fault: &Fault) -> bool {
        let host = self.host_addr(access.address);

        // An x86-64 processor gives no address, and may not say it was a store, for one that no
        // memory can have.
        if fault.address == 0 {
            let top = host >> 47;

            return top != 0 && top != (1 << 17) - 1;
        }

        fault.address.wrapping_sub(host) < access.bytes
            && fault.write.is_none_or(|write| write == access.write)
    }
}

/// What `op` loads and stores through program pointers. An access to the frame cannot fault.
fn accesses(op: &Op, code: &Code, regs: Registers, addresses: AddressMap) -> [Option<Access>; 3] {
    let get = |i: u32| regs.get(i);
    let one = |base: u32, off: i32, ty: Ty, write: bool| {
        [
            Some(Access {
                address: get(base).wrapping_add(off as i64 as u64),
                bytes: addresses.int_ty(ty).numeric_size(),
                write,
            }),
            None,
            None,
        ]
    };
    let bulk = |dst: u32, src: Option<u32>, bytes: u64| {
        [
            Some(Access {
                address: get(dst),
                bytes,
                write: true,
            }),
            src.map(|src| Access {
                address: get(src),
                bytes,
                write: false,
            }),
            None,
        ]
    };

    match *op {
        Op::Load {
            ty,
            base,
            off,
            ..
        } => one(base, off, ty, false),
        Op::Load8 {
            base,
            off,
            ..
        } => one(base, off, Ty::I8, false),
        Op::Load32 {
            base,
            off,
            ..
        } => one(base, off, Ty::I32, false),
        Op::Load64 {
            base,
            off,
            ..
        }
        | Op::Load64ThenLoad64 {
            base,
            off,
            ..
        } => one(base, off, Ty::I64, false),
        Op::Store {
            ty,
            base,
            off,
            ..
        }
        | Op::StoreImm {
            ty,
            base,
            off,
            ..
        } => one(base, off, ty, true),
        Op::Store8 {
            base,
            off,
            ..
        } => one(base, off, Ty::I8, true),
        Op::Store32 {
            base,
            off,
            ..
        } => one(base, off, Ty::I32, true),
        Op::Store64 {
            base,
            off,
            ..
        } => one(base, off, Ty::I64, true),
        Op::Copy {
            dst,
            src,
            size,
        } => bulk(dst, Some(src), u64::from(size)),
        Op::Zero {
            dst,
            size,
        } => bulk(dst, None, u64::from(size)),
        Op::MemCopy {
            dst,
            src,
            len,
        } => bulk(dst, Some(src), get(len)),
        Op::MemSet {
            dst,
            len,
            ..
        } => bulk(dst, None, get(len)),
        // Its operands are the addresses of numbers, the result's first when it has no register,
        // but for the count of a shift and the number to widen.
        Op::WideInt {
            op,
            has_result,
            nargs,
            at,
            ..
        } => {
            let addresses = match op {
                WideIntOp::FromS64 | WideIntOp::FromU64 => 1,
                WideIntOp::Shl | WideIntOp::Shr => 2,
                _ => nargs as usize,
            };
            let pool = &code.pool[at as usize..][..addresses];

            std::array::from_fn(|i| {
                pool.get(i).map(|&reg| Access {
                    address: get(reg),
                    bytes: 16,
                    write: i == 0 && !has_result,
                })
            })
        }
        _ => [None; 3],
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::guard::REGISTERS;
    use super::*;

    /// Two stores through one register, on lines 1 and 2, with an op on line 3 that runs an IR
    /// instruction.
    fn two_stores() -> Code {
        let store = Op::Store64 {
            base: 0,
            off: 8,
            value: 1,
        };

        Code {
            ops: vec![
                store,
                store,
                Op::Ir {
                    block: 0,
                    inst: 0,
                    loc: 2,
                },
            ],
            blocks: Vec::new(),
            block_at: vec![0; 3],
            pool: Vec::new(),
            locs: vec![(0, 1, 1), (0, 2, 1), (0, 3, 1)],
            loc_marks: vec![(0, 0), (1, 1), (2, 2)],
            regs: 2,
            value_regs: Vec::new(),
            source: (0, 0, 0, 0),
        }
    }

    /// The line a store to `address` is found at when a machine register holds the address of
    /// op `cursor`.
    fn line(address: u64, write: bool, cursor: Option<usize>) -> Option<u32> {
        let layout = crate::layout::DataLayout::host();
        let interp = Interp::new(Box::new(crate::interp::host::NativeHost), layout);
        let code = two_stores();
        let values = [0x1000_0000_u64, 7];
        let regs = interp
            .memory()
            .registers(values.as_ptr().expose_provenance() as u64);
        let mut registers = [0; REGISTERS];

        registers[4] = cursor.map_or(0, |op| (&raw const code.ops[op]).addr() as u64);

        interp
            .faulted_access(
                &code,
                regs,
                &Fault {
                    // The processor names the machine's address, not the program's.
                    address: interp.host_addr(address),
                    write: Some(write),
                    registers,
                },
            )
            .and_then(|op| op.loc)
            .map(|loc| loc.1)
    }

    #[test]
    fn the_op_the_cursor_is_at_is_the_one_that_faulted() {
        assert_eq!(line(0x1000_0008, true, Some(0)), Some(1));
        assert_eq!(line(0x1000_0008, true, Some(1)), Some(2));
        // The last byte of the access is the first of a page.
        assert_eq!(line(0x1000_000f, true, Some(1)), Some(2));
        assert_eq!(line(0x1000_0008, true, None), Some(1));
    }

    #[test]
    fn a_fault_of_no_op_has_none() {
        assert_eq!(line(0x1000_0010, true, Some(1)), None);
        assert_eq!(line(0x1000_0008, false, Some(1)), None);
        // The instruction that ran is one that notes its own location.
        assert_eq!(line(0x1000_0008, true, Some(2)), None);
    }
}
