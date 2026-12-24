//! AES and SHA, from the architecture's descriptions of them.
use super::super::Sem;
use super::{Bytes, Run, lane, set_lane};
use crate::aes::{mix_columns, round};

fn words(v: &Bytes) -> [u32; 4] {
    std::array::from_fn(|i| u32::try_from(lane(v, 4, i)).unwrap_or(0))
}

fn doubles(v: &Bytes) -> [u64; 2] {
    std::array::from_fn(|i| lane(v, 8, i))
}

fn from_words(words: [u32; 4]) -> Bytes {
    let mut out = [0; 16];

    for (i, word) in words.into_iter().enumerate() {
        set_lane(&mut out, 4, i, u64::from(word));
    }

    out
}

fn from_doubles(values: [u64; 2]) -> Bytes {
    let mut out = [0; 16];

    for (i, value) in values.into_iter().enumerate() {
        set_lane(&mut out, 8, i, value);
    }

    out
}

fn choose(x: u32, y: u32, z: u32) -> u32 {
    ((y ^ z) & x) ^ z
}

fn majority(x: u32, y: u32, z: u32) -> u32 {
    (x & y) | ((x | y) & z)
}

/// `sha1c`, `sha1p` and `sha1m`: four rounds on `abcd`, with `e` in the other operand.
fn sha1_rounds(mut x: [u32; 4], mut y: u32, w: [u32; 4], f: fn(u32, u32, u32) -> u32) -> [u32; 4] {
    for word in w {
        let t = f(x[1], x[2], x[3]);
        let top = y
            .wrapping_add(x[0].rotate_left(5))
            .wrapping_add(t)
            .wrapping_add(word);

        x[1] = x[1].rotate_left(30);
        // The five words rotate by one.
        y = x[3];
        x = [top, x[0], x[1], x[2]];
    }

    x
}

fn sha256_rounds(mut x: [u32; 4], mut y: [u32; 4], w: [u32; 4]) -> ([u32; 4], [u32; 4]) {
    for word in w {
        let choice = choose(y[0], y[1], y[2]);
        let major = majority(x[0], x[1], x[2]);
        let sum1 = y[0].rotate_right(6) ^ y[0].rotate_right(11) ^ y[0].rotate_right(25);
        let sum0 = x[0].rotate_right(2) ^ x[0].rotate_right(13) ^ x[0].rotate_right(22);
        let t = y[3]
            .wrapping_add(sum1)
            .wrapping_add(choice)
            .wrapping_add(word);
        let e = t.wrapping_add(x[3]);
        let a = t.wrapping_add(sum0).wrapping_add(major);

        y = [e, y[0], y[1], y[2]];
        x = [a, x[0], x[1], x[2]];
    }

    (x, y)
}

fn sha1(run: &mut Run, which: u8) {
    let d = words(&run.vector(0));
    let n = words(&run.vector(1));
    let out = match which {
        3 => [n[0].rotate_left(30), 0, 0, 0],
        5 => {
            let t = [d[0] ^ n[1], d[1] ^ n[2], d[2] ^ n[3], d[3]];

            [
                t[0].rotate_left(1),
                t[1].rotate_left(1),
                t[2].rotate_left(1),
                t[3].rotate_left(1) ^ t[0].rotate_left(2),
            ]
        }
        _ => {
            let m = words(&run.vector(2));

            match which {
                0 => sha1_rounds(d, n[0], m, choose),
                1 => sha1_rounds(d, n[0], m, |x, y, z| x ^ y ^ z),
                2 => sha1_rounds(d, n[0], m, majority),
                _ => [
                    d[2] ^ d[0] ^ m[0],
                    d[3] ^ d[1] ^ m[1],
                    n[0] ^ d[2] ^ m[2],
                    n[1] ^ d[3] ^ m[3],
                ],
            }
        }
    };

    run.set_vector(0, &from_words(out), 16);
}

fn sha256(run: &mut Run, which: u8) {
    let d = words(&run.vector(0));
    let n = words(&run.vector(1));
    let small1 = |x: u32| x.rotate_right(17) ^ x.rotate_right(19) ^ x >> 10;
    let out = match which {
        0 => sha256_rounds(d, n, words(&run.vector(2))).0,
        1 => sha256_rounds(n, d, words(&run.vector(2))).1,
        2 => {
            let next = [d[1], d[2], d[3], n[0]];

            std::array::from_fn(|i| {
                let x = next[i];
                let small = x.rotate_right(7) ^ x.rotate_right(18) ^ x >> 3;

                d[i].wrapping_add(small)
            })
        }
        _ => {
            let m = words(&run.vector(2));
            let t = [n[1], n[2], n[3], m[0]];
            let first = small1(m[2]).wrapping_add(d[0]).wrapping_add(t[0]);
            let second = small1(m[3]).wrapping_add(d[1]).wrapping_add(t[1]);

            [
                first,
                second,
                small1(first).wrapping_add(d[2]).wrapping_add(t[2]),
                small1(second).wrapping_add(d[3]).wrapping_add(t[3]),
            ]
        }
    };

    run.set_vector(0, &from_words(out), 16);
}

fn sha512(run: &mut Run, which: u8) {
    let d = doubles(&run.vector(0));
    let n = doubles(&run.vector(1));
    let big1 = |x: u64| x.rotate_right(14) ^ x.rotate_right(18) ^ x.rotate_right(41);
    let big0 = |x: u64| x.rotate_right(28) ^ x.rotate_right(34) ^ x.rotate_right(39);
    let small0 = |x: u64| x.rotate_right(1) ^ x.rotate_right(8) ^ x >> 7;
    let small1 = |x: u64| x.rotate_right(19) ^ x.rotate_right(61) ^ x >> 6;
    let out = match which {
        0 => {
            let m = doubles(&run.vector(2));
            let high = ((m[1] & n[0]) ^ (!m[1] & n[1]))
                .wrapping_add(big1(m[1]))
                .wrapping_add(d[1]);
            let t = high.wrapping_add(m[0]);
            let low = ((t & m[1]) ^ (!t & n[0]))
                .wrapping_add(big1(t))
                .wrapping_add(d[0]);

            [low, high]
        }
        1 => {
            let m = doubles(&run.vector(2));
            let high = ((n[0] & m[1]) ^ (n[0] & m[0]) ^ (m[1] & m[0]))
                .wrapping_add(big0(m[0]))
                .wrapping_add(d[1]);
            let low = ((high & m[0]) ^ (high & m[1]) ^ (m[1] & m[0]))
                .wrapping_add(big0(high))
                .wrapping_add(d[0]);

            [low, high]
        }
        2 => [
            d[0].wrapping_add(small0(d[1])),
            d[1].wrapping_add(small0(n[0])),
        ],
        _ => {
            let m = doubles(&run.vector(2));
            std::array::from_fn(|i| d[i].wrapping_add(small1(n[i])).wrapping_add(m[i]))
        }
    };

    run.set_vector(0, &from_doubles(out), 16);
}

pub(super) fn run(run: &mut Run) {
    match run.insn.instruction.sem {
        Sem::Aes(which) => {
            let d = run.vector(0);
            let n = run.vector(1);
            let out = match which {
                // Add the key, then substitute and shift.
                0 | 1 => {
                    let keyed: Bytes = std::array::from_fn(|i| d[i] ^ n[i]);
                    round(&keyed, which == 1, true)
                }
                _ => mix_columns(&n, which == 3),
            };

            run.set_vector(0, &out, 16);
        }
        Sem::Sha1(which) => sha1(run, which),
        Sem::Sha256(which) => sha256(run, which),
        Sem::Sha512(which) => sha512(run, which),
        Sem::Rax1 => {
            let (n, m) = (doubles(&run.vector(1)), doubles(&run.vector(2)));
            let out = std::array::from_fn(|i| n[i] ^ m[i].rotate_left(1));

            run.set_vector(0, &from_doubles(out), 16);
        }
        Sem::Eor3 | Sem::Bcax => {
            let (n, m, a) = (run.vector(1), run.vector(2), run.vector(3));
            let clear = run.insn.instruction.sem == Sem::Bcax;
            let out: Bytes = std::array::from_fn(|i| {
                if clear {
                    n[i] ^ (m[i] & !a[i])
                } else {
                    n[i] ^ m[i] ^ a[i]
                }
            });

            run.set_vector(0, &out, 16);
        }
        _ => {
            let (n, m) = (doubles(&run.vector(1)), doubles(&run.vector(2)));
            let by = u32::try_from(run.imm(3)).unwrap_or(0) % 64;
            let out = std::array::from_fn(|i| (n[i] ^ m[i]).rotate_right(by));

            run.set_vector(0, &from_doubles(out), 16);
        }
    }
}
