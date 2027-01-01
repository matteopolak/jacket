//! The interpreter's program-memory accessor (`jaic::program_memory`) driven by a sequence of
//! operations over a buffer, each checked against the same operation on a plain slice.
//!
//! Every address stays inside the buffer, so a sanitizer build reports any access the accessor
//! makes outside the bytes it was asked for, and the comparison catches a wrong result (a byte
//! order mix-up, a copy that mishandles overlap, a fast path with the wrong width).
#![allow(
    clippy::disallowed_methods,
    reason = "the accessor works in host byte order, so the expected bytes are host-order too"
)]
use std::sync::atomic::{AtomicU8, AtomicU16, AtomicU32, AtomicU64, Ordering};

use arbitrary::{Result, Unstructured};
use jaic::ir::Ty;
use jaic::layout::Endian;
use jaic::program_memory::{HostAddr, ProgramMemory};

/// Bytes the operations work on.
const LEN: usize = 96;

/// One operation; offsets and lengths are reduced into the buffer before use.
#[derive(Debug)]
enum Op {
    Load {
        ty: u8,
        at: u8,
    },
    Store {
        ty: u8,
        at: u8,
        value: u64,
    },
    ReadUint {
        at: u8,
        size: u8,
        big: bool,
    },
    WriteUint {
        at: u8,
        size: u8,
        big: bool,
        value: u64,
    },
    Read {
        at: u8,
        len: u8,
    },
    Write {
        at: u8,
        bytes: Vec<u8>,
    },
    WriteUnits {
        at: u8,
        units: Vec<u16>,
    },
    Copy {
        to: u8,
        from: u8,
        len: u8,
    },
    Fill {
        at: u8,
        byte: u8,
        len: u8,
    },
    Compare {
        a: u8,
        b: u8,
        len: u8,
    },
    Atomic {
        width: u8,
        at: u8,
        value: u64,
    },
    Registers {
        at: u8,
        index: u8,
        value: u64,
    },
}

impl Op {
    /// The next operation in `u`.
    fn next(u: &mut Unstructured<'_>) -> Result<Op> {
        Ok(match u.arbitrary::<u8>()? % 12 {
            0 => Op::Load {
                ty: u.arbitrary()?,
                at: u.arbitrary()?,
            },
            1 => Op::Store {
                ty: u.arbitrary()?,
                at: u.arbitrary()?,
                value: u.arbitrary()?,
            },
            2 => Op::ReadUint {
                at: u.arbitrary()?,
                size: u.arbitrary()?,
                big: u.arbitrary()?,
            },
            3 => Op::WriteUint {
                at: u.arbitrary()?,
                size: u.arbitrary()?,
                big: u.arbitrary()?,
                value: u.arbitrary()?,
            },
            4 => Op::Read {
                at: u.arbitrary()?,
                len: u.arbitrary()?,
            },
            5 => Op::Write {
                at: u.arbitrary()?,
                bytes: u.arbitrary()?,
            },
            6 => Op::WriteUnits {
                at: u.arbitrary()?,
                units: u.arbitrary()?,
            },
            7 => Op::Copy {
                to: u.arbitrary()?,
                from: u.arbitrary()?,
                len: u.arbitrary()?,
            },
            8 => Op::Fill {
                at: u.arbitrary()?,
                byte: u.arbitrary()?,
                len: u.arbitrary()?,
            },
            9 => Op::Compare {
                a: u.arbitrary()?,
                b: u.arbitrary()?,
                len: u.arbitrary()?,
            },
            10 => Op::Atomic {
                width: u.arbitrary()?,
                at: u.arbitrary()?,
                value: u.arbitrary()?,
            },
            _ => Op::Registers {
                at: u.arbitrary()?,
                index: u.arbitrary()?,
                value: u.arbitrary()?,
            },
        })
    }
}

/// The scalar types a register holds, and their sizes.
const TYPES: [(Ty, usize); 7] = [
    (Ty::I8, 1),
    (Ty::I16, 2),
    (Ty::I32, 4),
    (Ty::F32, 4),
    (Ty::I64, 8),
    (Ty::F64, 8),
    (Ty::Ptr, 8),
];

/// `at` reduced to an offset with `len` bytes after it.
fn place(at: u8, len: usize) -> usize {
    usize::from(at) % (LEN - len + 1)
}

/// The low `size` bytes of `value` in byte order `big`.
fn encode(value: u64, size: usize, big: bool) -> Vec<u8> {
    let bytes = value.to_le_bytes();
    let mut out = bytes[..size].to_vec();

    if big {
        out.reverse();
    }

    out
}

/// Runs the operations `data` describes; panics when the accessor and the slice disagree.
pub fn program_memory(data: &[u8]) {
    let mut u = Unstructured::new(data);
    // Eight-byte aligned, so aligned atomics and registers have a place.
    let mut words = [0u64; LEN / 8];
    let base = HostAddr(words.as_mut_ptr().expose_provenance() as u64);
    let mut model = [0u8; LEN];
    // SAFETY: every address below is reduced into `words`, which outlives `memory`, and no Rust
    // reference to `words` is used until the end.
    let memory = unsafe { ProgramMemory::new() };
    let bytes = |words: &[u64; LEN / 8]| -> Vec<u8> {
        words.iter().flat_map(|w| w.to_ne_bytes()).collect()
    };

    // `arbitrary` answers zeros once the input is used up, so stop there rather than on an error.
    while !u.is_empty() {
        let Ok(op) = Op::next(&mut u) else {
            break;
        };

        let at = |offset: usize| base + offset as u64;

        match op {
            Op::Load {
                ty,
                at: offset,
            } => {
                let (ty, size) = TYPES[usize::from(ty) % TYPES.len()];
                let offset = place(offset, size);
                let mut expected = [0u8; 8];

                expected[..size].copy_from_slice(&model[offset..offset + size]);
                assert_eq!(memory.load(ty, at(offset)), u64::from_ne_bytes(expected));
            }
            Op::Store {
                ty,
                at: offset,
                value,
            } => {
                let (ty, size) = TYPES[usize::from(ty) % TYPES.len()];
                let offset = place(offset, size);

                memory.store(ty, at(offset), value);
                model[offset..offset + size].copy_from_slice(&value.to_ne_bytes()[..size]);
            }
            Op::ReadUint {
                at: offset,
                size,
                big,
            } => {
                let size = 1 + usize::from(size) % 8;
                let offset = place(offset, size);
                let order = if big {
                    Endian::Big
                } else {
                    Endian::Little
                };
                let mut value = 0u64;

                for (i, byte) in model[offset..offset + size].iter().enumerate() {
                    let place = if big {
                        size - 1 - i
                    } else {
                        i
                    };

                    value |= u64::from(*byte) << (8 * place);
                }

                assert_eq!(memory.read_uint(at(offset), size, order), value);
            }
            Op::WriteUint {
                at: offset,
                size,
                big,
                value,
            } => {
                let size = 1 + usize::from(size) % 8;
                let offset = place(offset, size);
                let order = if big {
                    Endian::Big
                } else {
                    Endian::Little
                };

                memory.write_uint(at(offset), size, order, value);
                model[offset..offset + size].copy_from_slice(&encode(value, size, big));
            }
            Op::Read {
                at: offset,
                len,
            } => {
                let len = usize::from(len) % (LEN + 1);
                let offset = place(offset, len);

                assert_eq!(
                    memory.read_vec(at(offset), len),
                    model[offset..offset + len]
                );
            }
            Op::Write {
                at: offset,
                mut bytes,
            } => {
                bytes.truncate(LEN);
                let offset = place(offset, bytes.len());

                memory.write(at(offset), &bytes);
                model[offset..offset + bytes.len()].copy_from_slice(&bytes);
            }
            Op::WriteUnits {
                at: offset,
                mut units,
            } => {
                units.truncate(LEN / 2);
                let offset = place(offset, 2 * units.len());

                memory.write_units(at(offset), &units);
                let raw: Vec<u8> = units.iter().flat_map(|u| u.to_ne_bytes()).collect();

                model[offset..offset + raw.len()].copy_from_slice(&raw);
            }
            Op::Copy {
                to,
                from,
                len,
            } => {
                let len = usize::from(len) % (LEN + 1);
                let (to, from) = (place(to, len), place(from, len));

                memory.copy(at(to), at(from), len);
                model.copy_within(from..from + len, to);
            }
            Op::Fill {
                at: offset,
                byte,
                len,
            } => {
                let len = usize::from(len) % (LEN + 1);
                let offset = place(offset, len);

                memory.fill(at(offset), byte, len);
                model[offset..offset + len].fill(byte);
            }
            Op::Compare {
                a,
                b,
                len,
            } => {
                let len = usize::from(len) % (LEN + 1);
                let (a, b) = (place(a, len), place(b, len));

                assert_eq!(
                    memory.compare(at(a), at(b), len),
                    model[a..a + len].cmp(&model[b..b + len])
                );
            }
            Op::Atomic {
                width,
                at: offset,
                value,
            } => {
                let size = 1usize << (width % 4);
                let offset = place(offset, size) / size * size;
                let old = match size {
                    1 => u64::from(
                        memory
                            .atomic::<AtomicU8>(at(offset))
                            .swap(value as u8, Ordering::SeqCst),
                    ),
                    2 => u64::from(
                        memory
                            .atomic::<AtomicU16>(at(offset))
                            .fetch_add(value as u16, Ordering::SeqCst),
                    ),
                    4 => u64::from(
                        memory
                            .atomic::<AtomicU32>(at(offset))
                            .fetch_xor(value as u32, Ordering::SeqCst),
                    ),
                    _ => memory
                        .atomic::<AtomicU64>(at(offset))
                        .fetch_or(value, Ordering::SeqCst),
                };
                let mut current = [0u8; 8];

                current[..size].copy_from_slice(&model[offset..offset + size]);
                let current = u64::from_ne_bytes(current);

                assert_eq!(old, current);
                let new = match size {
                    1 => value,
                    2 => current.wrapping_add(value),
                    4 => current ^ value,
                    _ => current | value,
                };

                model[offset..offset + size].copy_from_slice(&new.to_ne_bytes()[..size]);
            }
            Op::Registers {
                at: offset,
                index,
                value,
            } => {
                let count = LEN / 8;
                let first = usize::from(offset) % count;
                let index = usize::from(index) % (count - first);
                let registers = memory.registers(at(8 * first));

                registers.set(index as u32, value);
                let place = 8 * (first + index);

                model[place..place + 8].copy_from_slice(&value.to_ne_bytes());
                assert_eq!(registers.get(index as u32), value);
                let sum = registers.with(index + 1, |slice| {
                    slice.iter().fold(0u64, |a, &w| a.wrapping_add(w))
                });
                let expected = (first..=first + index).fold(0u64, |a, w| {
                    a.wrapping_add(u64::from_ne_bytes(
                        model[8 * w..8 * w + 8].try_into().unwrap(),
                    ))
                });

                assert_eq!(sum, expected);
            }
        }
    }

    assert_eq!(bytes(&words), model);
}
