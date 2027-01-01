//! `ProgramMemory` over a buffer, checked against the same operations on a slice. These run
//! under Miri (`tools/ci/run_miri.py`), which catches an out-of-bounds or misaligned access.
#![allow(
    clippy::disallowed_methods,
    reason = "the accessor works in host byte order, so the expected bytes are host-order too"
)]
use std::sync::atomic::Ordering::SeqCst;

use super::HostAddr;
use super::*;

const LEN: usize = 64;

/// A buffer the accessor works on, and the address of its first byte.
struct Buffer {
    bytes: Box<[u8; LEN]>,
}

impl Buffer {
    fn new() -> Self {
        let mut bytes = Box::new([0u8; LEN]);

        for (i, b) in bytes.iter_mut().enumerate() {
            *b = i as u8;
        }

        Buffer {
            bytes,
        }
    }

    /// The buffer's host address, with its provenance exposed for `ProgramMemory`.
    fn base(&mut self) -> HostAddr {
        HostAddr(self.bytes.as_mut_ptr().expose_provenance() as u64)
    }
}

fn memory() -> ProgramMemory {
    // SAFETY: every test passes addresses inside its own live buffer.
    unsafe { ProgramMemory::new() }
}

#[test]
fn loads_and_stores_every_width_unaligned() {
    let mut buffer = Buffer::new();
    let base = buffer.base();
    let m = memory();

    for (ty, size) in [
        (Ty::I8, 1),
        (Ty::I16, 2),
        (Ty::I32, 4),
        (Ty::F32, 4),
        (Ty::I64, 8),
        (Ty::F64, 8),
        (Ty::Ptr, 8),
    ] {
        let at = base + 3;
        let value = 0xF1E2_D3C4_B5A6_9788u64;

        m.store(ty, at, value);
        let mask = if size == 8 {
            u64::MAX
        } else {
            (1 << (8 * size)) - 1
        };

        assert_eq!(m.load(ty, at), value & mask, "{ty:?}");
        assert_eq!(&buffer.bytes[3..3 + size], &value.to_ne_bytes()[..size]);
    }
}

#[test]
fn uints_of_every_size_in_both_byte_orders() {
    let mut buffer = Buffer::new();
    let base = buffer.base();
    let m = memory();

    for order in [Endian::Little, Endian::Big] {
        for size in 1..=8 {
            let value = 0x0807_0605_0403_0201u64 & (u64::MAX >> (64 - 8 * size));

            m.write_uint(base + 5, size, order, value);
            let stored = &buffer.bytes[5..5 + size];
            let expected: Vec<u8> = match order {
                Endian::Little => (1..=size as u8).collect(),
                Endian::Big => (1..=size as u8).rev().collect(),
            };

            assert_eq!(stored, &expected[..], "{order:?} {size}");
            assert_eq!(
                m.read_uint(base + 5, size, order),
                value,
                "{order:?} {size}"
            );
        }
    }
}

#[test]
fn copies_overlap_both_ways() {
    for len in [0, 1, 3, 4, 8, 16, 17, 40] {
        for (to, from) in [(0usize, 2usize), (2, 0), (10, 10)] {
            let mut buffer = Buffer::new();
            let base = buffer.base();
            let mut model = *buffer.bytes;

            memory().copy(base + to as u64, base + from as u64, len);
            model.copy_within(from..from + len, to);
            assert_eq!(*buffer.bytes, model, "copy {len} bytes from {from} to {to}");
        }
    }
}

#[test]
fn fills_and_zeroes() {
    for len in [0, 1, 2, 4, 8, 16, 33] {
        for byte in [0, 0xAB] {
            let mut buffer = Buffer::new();
            let base = buffer.base();
            let mut model = *buffer.bytes;

            memory().fill(base + 7, byte, len);
            model[7..7 + len].fill(byte);
            assert_eq!(*buffer.bytes, model, "fill {len} bytes with {byte:#x}");
        }
    }
}

#[test]
fn reads_writes_and_compares_byte_ranges() {
    let mut buffer = Buffer::new();
    let base = buffer.base();
    let m = memory();

    m.write(base + 10, b"hello");
    assert_eq!(m.read_vec(base + 10, 5), b"hello");
    m.write_units(base + 20, &[0x0201u16, 0x0403]);
    assert_eq!(
        buffer.bytes[20..24],
        [0x0201u16.to_ne_bytes(), 0x0403u16.to_ne_bytes()].concat()[..]
    );
    m.write(base + 30, b"help!");
    assert_eq!(m.compare(base + 10, base + 30, 3), Ordering::Equal);
    assert_eq!(m.compare(base + 10, base + 30, 4), b"hell".cmp(b"help"));
    assert_eq!(m.compare(base + 30, base + 10, 4), Ordering::Greater);
}

#[test]
fn empty_ranges_may_be_null() {
    let m = memory();
    let null = HostAddr(0);

    m.read(null, &mut []);
    m.write(null, &[]);
    m.write_units::<u32>(null, &[]);
    m.copy(null, null, 0);
    m.fill(null, 1, 0);
    assert_eq!(m.compare(null, null, 0), Ordering::Equal);
    assert!(m.read_vec(null, 0).is_empty());
}

#[test]
fn atomics_of_every_width() {
    let mut words = [0u64; 4];
    let base = HostAddr(words.as_mut_ptr().expose_provenance() as u64);
    let m = memory();

    m.atomic::<AtomicU8>(base + 1).store(7, SeqCst);
    assert_eq!(m.atomic::<AtomicU16>(base + 2).fetch_add(3, SeqCst), 0);
    assert_eq!(m.atomic::<AtomicU32>(base + 4).swap(9, SeqCst), 0);
    assert_eq!(
        m.atomic::<AtomicU64>(base + 8)
            .compare_exchange(0, 5, SeqCst, SeqCst),
        Ok(0)
    );
    assert_eq!(m.load(Ty::I8, base + 1), 7);
    assert_eq!(m.load(Ty::I16, base + 2), 3);
    assert_eq!(m.load(Ty::I32, base + 4), 9);
    assert_eq!(words[1], 5);
}

#[test]
#[should_panic(expected = "misaligned atomic")]
fn a_misaligned_atomic_panics() {
    let mut words = [0u64; 2];
    let base = HostAddr(words.as_mut_ptr().expose_provenance() as u64);

    memory().atomic::<AtomicU32>(base + 2);
}

/// A run of random operations, each checked against the same operation on a slice.
#[test]
fn random_operations_match_a_slice() {
    let mut buffer = Buffer::new();
    let base = buffer.base();
    let mut model = *buffer.bytes;
    let m = memory();
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = |below: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % below as u64) as usize
    };
    let rounds = if cfg!(miri) {
        200
    } else {
        5000
    };

    for _ in 0..rounds {
        let len = next(20);
        let (a, b) = (next(LEN - len + 1), next(LEN - len + 1));

        match next(4) {
            0 => {
                m.copy(base + a as u64, base + b as u64, len);
                model.copy_within(b..b + len, a);
            }
            1 => {
                let byte = next(3) as u8;

                m.fill(base + a as u64, byte, len);
                model[a..a + len].fill(byte);
            }
            2 => {
                assert_eq!(
                    m.compare(base + a as u64, base + b as u64, len),
                    model[a..a + len].cmp(&model[b..b + len])
                );
            }
            _ => {
                let size = 1 + next(8);
                let a = next(LEN - size + 1);
                let order = if next(2) == 0 {
                    Endian::Little
                } else {
                    Endian::Big
                };
                let value = (next(usize::MAX) as u64) & (u64::MAX >> (64 - 8 * size));

                m.write_uint(base + a as u64, size, order, value);
                let bytes = &mut model[a..a + size];

                for (i, byte) in bytes.iter_mut().enumerate() {
                    let place = if order == Endian::Big {
                        size - 1 - i
                    } else {
                        i
                    };

                    *byte = (value >> (8 * place)) as u8;
                }

                assert_eq!(m.read_uint(base + a as u64, size, order), value);
            }
        }

        assert_eq!(*buffer.bytes, model);
    }
}
