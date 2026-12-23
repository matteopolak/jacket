//! The AES round and its field arithmetic, which both architectures compute.

/// `a * b` in `GF(2^8)` modulo `x^8 + x^4 + x^3 + x + 1`.
pub(crate) fn multiply(a: u8, b: u8) -> u8 {
    let (mut a, mut b, mut product) = (a, b, 0);

    for _ in 0..8 {
        if b & 1 != 0 {
            product ^= a;
        }

        let carry = a & 0x80 != 0;

        a <<= 1;

        if carry {
            a ^= 0x1b;
        }

        b >>= 1;
    }

    product
}

/// The multiplicative inverse, with zero its own: `a^254`.
pub(crate) fn inverse(a: u8) -> u8 {
    let mut result = 1;
    let mut power = a;

    for bit in 0..8 {
        if 254 >> bit & 1 != 0 {
            result = multiply(result, power);
        }

        power = multiply(power, power);
    }

    result
}

pub(crate) fn substitute(a: u8) -> u8 {
    let x = inverse(a);
    x ^ x.rotate_left(1) ^ x.rotate_left(2) ^ x.rotate_left(3) ^ x.rotate_left(4) ^ 0x63
}

pub(crate) fn substitute_back(a: u8) -> u8 {
    let x = a.rotate_left(1) ^ a.rotate_left(3) ^ a.rotate_left(6) ^ 0x05;
    inverse(x)
}

fn mix(column: [u8; 4], by: [u8; 4]) -> [u8; 4] {
    std::array::from_fn(|row| {
        (0..4).fold(0, |sum, i| sum ^ multiply(column[i], by[(i + 4 - row) % 4]))
    })
}

/// One 128-bit AES round without its key.
pub(crate) fn round(state: &[u8], decrypt: bool, last: bool) -> [u8; 16] {
    let mut shifted = [0; 16];

    for (i, byte) in shifted.iter_mut().enumerate() {
        let (column, row) = (i / 4, i % 4);
        let from = if decrypt {
            (column + 4 - row) % 4
        } else {
            (column + row) % 4
        };

        *byte = state[from * 4 + row];
    }

    for byte in &mut shifted {
        *byte = if decrypt {
            substitute_back(*byte)
        } else {
            substitute(*byte)
        };
    }

    if last {
        return shifted;
    }

    mix_columns(&shifted, decrypt)
}

pub(crate) fn mix_columns(state: &[u8], inverted: bool) -> [u8; 16] {
    let by = if inverted {
        [14, 11, 13, 9]
    } else {
        [2, 3, 1, 1]
    };
    let mut out = [0; 16];

    for column in 0..4 {
        let at = column * 4;
        let mixed = mix(std::array::from_fn(|i| state[at + i]), by);

        out[at..at + 4].copy_from_slice(&mixed);
    }

    out
}
