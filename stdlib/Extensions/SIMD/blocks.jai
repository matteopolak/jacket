// Two building blocks that processors have instructions for: a carry-less multiply and one AES
// decryption round. Each runs the instruction where the program is built for x86-64 and the
// processor has it, and otherwise computes the same result with ordinary operations, at compile
// time and on every other target too. Call them on any processor.

// The product of `a` and `b` as polynomials over GF(2): the shifted copies of `a` that the 1 bits of
// `b` pick are combined with xor instead of addition. Lane 0 holds bits 0 to 63 of the 127-bit
// product. CRC folding and GCM authentication are built on it. x86-64 runs `pclmulqdq`.
//
// ```jai
// SIMD :: #import "Extensions/SIMD";
//
// // (x + 1) * (x + 1) is x*x + 1: the two middle terms cancel.
// square := SIMD.carryless_multiply(0b11, 0b11);
// assert(square[0] == 0b101 && square[1] == 0);
// ```
carryless_multiply :: (a: u64, b: u64) -> u64x2 {
    #if CPU == .X64 {
        if !#compile_time && cpu_features().carryless_multiply {
            left := u64.[a, 0];
            right := u64.[b, 0];
            out: u64x2;
            from := left.data;
            by := right.data;
            to := out.lanes.data;

            #asm {
                movdqu.x product:, [from];
                movdqu.x factor:, [by];
                pclmulqdq.x product, product, factor, 0;
                movdqu.x [to], product;
            }

            return out;
        }
    }

    low, high: u64;

    // Every bit of `b` costs the same, whatever its value.
    for 0..63 {
        picked := a & (0 - ((b >> it) & 1));

        low ^= picked << it;
        // Two shifts, since one by 64 for bit 0 would not clear the word.
        high ^= (picked >> 1) >> (63 - it);
    }

    out: u64x2;

    out.lanes = u64.[low, high];

    return out;
}

// One round of AES decryption as the equivalent inverse cipher does it: InvShiftRows, InvSubBytes
// and InvMixColumns on `state`, then xor with `round_key`. Lane 0 is the first byte of the block.
// Meow hash mixes with it. x86-64 runs `aesdec`. The ordinary code looks bytes up in a table, so it
// does not run in constant time: do not decrypt secrets with it.
//
// ```jai
// SIMD :: #import "Extensions/SIMD";
//
// zero: SIMD.u8x16;
// // InvSubBytes turns 0 into 0x52, and InvMixColumns keeps a column of equal bytes.
// assert(SIMD.aes_decrypt_round(zero, zero)[0] == 0x52);
// ```
aes_decrypt_round :: (state: u8x16, round_key: u8x16) -> u8x16 {
    #if CPU == .X64 {
        if !#compile_time && cpu_features().aes {
            block := state;
            key := round_key;
            to := block.lanes.data;
            with := key.lanes.data;

            #asm {
                movdqu.x value:, [to];
                movdqu.x xored:, [with];
                aesdec.x value, value, xored;
                movdqu.x [to], value;
            }

            return block;
        }
    }

    shifted: [16] u8;

    for column: 0..3 for row : 0..3 {
        shifted[column * 4 + row] = INVERSE_SBOX[state.lanes[((column - row + 4) % 4) * 4 + row]];
    }

    out: u8x16;

    for column: 0..3 for row : 0..3 {
        at := column * 4;

        out.lanes[at + row] = cast(u8) (field_multiply(shifted[at + row], 14) ^ field_multiply(shifted[at + (row + 1) % 4], 11) ^
            field_multiply(shifted[at + (row + 2) % 4], 13) ^ field_multiply(shifted[at + (row + 3) % 4], 9) ^ round_key.lanes[at + row]);
    }

    return out;
}

#scope_file

// The product in the AES field, GF(2^8) modulo x^8 + x^4 + x^3 + x + 1.
field_multiply :: (value: u32, by: u32) -> u32 {
    a := value;
    b := by;
    result: u32;

    for 0..7 {
        result ^= a & (0 - (b & 1));
        a = ((a << 1) ^ (0x1B * (a >> 7))) & 0xFF;
        b >>= 1;
    }

    return result;
}

// The AES S-box backwards: the S-box is the field inverse followed by an affine transform.
inverse_sbox :: () -> [256] u8 {
    table: [256] u8;

    for n: 0..255 {
        inverse: u32 = 1;
        power := cast(u32) n;
        exponent := 254;

        // n^254 is the inverse of n, and 0 for 0.
        while exponent > 0 {
            if (exponent & 1) != 0 inverse = field_multiply(inverse, power);
            power = field_multiply(power, power);
            exponent >>= 1;
        }

        substituted := inverse;

        for 1..4 substituted ^= ((inverse << it) | (inverse >> (8 - it))) & 0xFF;

        table[substituted ^ 0x63] = cast(u8) n;
    }

    return table;
}

INVERSE_SBOX :: #run inverse_sbox();
