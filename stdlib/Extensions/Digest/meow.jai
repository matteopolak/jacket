// Meow hash 0.5, scalar version: it needs no AES instructions, so it runs on every target.
//
// Credits: Meow hash is by Casey Muratori and Molly Rocket, Inc. (zlib License,
// https://github.com/cmuratori/meow_hash). This is a Jai port of its 0.5 scalar algorithm; the license text is
// `LICENSE-meow_hash` in this folder, taken from commit aeb07a2e6341d5e81fbaa5369a066eb63a9692f6.

// The two little-endian 64-bit lanes of the Meow hash of `bytes`, as the reference writes them. `seed` is 128 bytes; the
// default is the reference's default seed. Meow reads the whole input at once, so it has no `begin` and `update`.
//
// ```jai
// #import "Extensions/Digest";
// lanes := meow_lanes(cast([] u8) "abc");
// assert(lanes[0] == 0x19f773ec430acc3b);
// assert(lanes[1] == 0x5f6d236b424c9ab4);
// ```
meow_lanes :: (bytes: [] u8, seed: [128] u8 = MEOW_DEFAULT_SEED) -> [2] u64 {
    assert(bytes.count >= 0 && (bytes.count == 0 || bytes.data != null));
    state: [8] Portable_Block;
    for 0..7 for j: 0..15 state[it].b[j] = seed[it * 16 + j];

    blocks := bytes.count / 256;
    for block: 0..blocks - 1 for lane : 0..7 {
        at := block * 256 + lane * 32;
        portable_mix(*state, lane, portable_load(bytes, at + 15), portable_load(bytes, at), portable_load(bytes, at + 1), portable_load(bytes, at + 16));
    }

    tail := blocks * 256;
    count := bytes.count - tail;
    remainder := count & 15;
    r1, r3: Portable_Block;

    for 0..remainder - 1 r1.b[it] = bytes[tail + (count & 0xF0) + it];

    if (count & 16) != 0 {
        r3 = r1;
        r1 = portable_load(bytes, tail + (count & 0xF0) - 16);
    }

    zero: Portable_Block;
    length := portable_length(cast(u64) bytes.count);

    portable_mix(*state, 0, portable_align(r1, r3, 15), r1, portable_align(r1, r3, 1), r3);
    portable_mix(*state, 1, portable_align(zero, length, 15), zero, portable_align(zero, length, 1), length);

    for 0..(count >> 5) - 1 {
        at := tail + it * 32;
        portable_mix(*state, (it + 2) % 8, portable_load(bytes, at + 15), portable_load(bytes, at), portable_load(bytes, at + 1), portable_load(bytes, at + 16));
    }

    for 0..11 portable_shuffle(*state, it % 8);

    portable_add(*state[0], state[2]);
    portable_add(*state[1], state[3]);
    portable_add(*state[4], state[6]);
    portable_add(*state[5], state[7]);
    portable_xor(*state[0], state[1]);
    portable_xor(*state[4], state[5]);
    portable_add(*state[0], state[4]);

    return .[portable_lane(state[0], 0), portable_lane(state[0], 8)];
}

#scope_module

MEOW_DEFAULT_SEED: [128] u8 : .[0x32, 0x43, 0xF6, 0xA8, 0x88, 0x5A, 0x30, 0x8D, 0x31, 0x31, 0x98, 0xA2, 0xE0, 0x37, 0x07, 0x34, 0x4A, 0x40, 0x93, 0x82, 0x22, 0x99, 0xF3, 0x1D, 0x00, 0x82, 0xEF, 0xA9, 0x8E, 0xC4, 0xE6, 0xC8, 0x94, 0x52, 0x82, 0x1E, 0x63, 0x8D, 0x01, 0x37, 0x7B, 0xE5, 0x46, 0x6C, 0xF3, 0x4E, 0x90, 0xC6, 0xCC, 0x0A, 0xC2, 0x9B, 0x7C, 0x97, 0xC5, 0x0D, 0xD3, 0xF8, 0x4D, 0x5B, 0x5B, 0x54, 0x70, 0x91, 0x79, 0x21, 0x6D, 0x5D, 0x98, 0x97, 0x9F, 0xB1, 0xBD, 0x13, 0x10, 0xBA, 0x69, 0x8D, 0xFB, 0x5A, 0xC2, 0xFF, 0xD7, 0x2D, 0xBD, 0x01, 0xAD, 0xFB, 0x7B, 0x8E, 0x1A, 0xFE, 0xD6, 0xA2, 0x67, 0xE9, 0x6B, 0xA7, 0xC9, 0x04, 0x5F, 0x12, 0xC7, 0xF9, 0x92, 0x4A, 0x19, 0x94, 0x7B, 0x39, 0x16, 0xCF, 0x70, 0x80, 0x1F, 0x2E, 0x28, 0x58, 0xEF, 0xC1, 0x66, 0x36, 0x92, 0x0D, 0x87, 0x15, 0x74, 0xE6];

Portable_Block :: struct {
    b: [16] u8;
}

portable_load :: (bytes: [] u8, at: int) -> Portable_Block {
    result: Portable_Block;
    for 0..15 result.b[it] = bytes[at + it];
    return result;
}

portable_lane :: (block: Portable_Block, at: int) -> u64 {
    value: u64;
    for 0..7 value |= (cast(u64) block.b[at + it]) << (it * 8);
    return value;
}

portable_length :: (value: u64) -> Portable_Block {
    result: Portable_Block;
    for 0..7 result.b[it] = cast(u8) ((value >> (it * 8)) & 255);
    return result;
}

portable_add :: (a: *Portable_Block, b: Portable_Block) #no_aoc {
    for lane: 0..1 {
        at := lane * 8;
        value := portable_lane(a.*, at) + portable_lane(b, at);
        for 0..7 a.b[at + it] = cast(u8) ((value >> (it * 8)) & 255);
    }
}

portable_xor :: (a: *Portable_Block, b: Portable_Block) {
    for 0..15 a.b[it] ^= b.b[it];
}

portable_align :: (high: Portable_Block, low: Portable_Block, offset: int) -> Portable_Block {
    result: Portable_Block;

    for 0..15 {
        at := it + offset;
        result.b[it] = ifx at < 16 then low.b[at] else high.b[at - 16];
    }

    return result;
}

portable_gf :: (a: u32, b: u32) -> u32 {
    x := a;
    y := b;
    result: u32;

    for 0..7 {
        if (y & 1) != 0 result ^= x;
        x <<= 1;
        if (x & 256) != 0 x ^= 0x11B;
        y >>= 1;
    }

    return result;
}

portable_sbox :: () -> [256] u8 {
    table: [256] u8;

    for n: 0..255 {
        // Inverse affine transform, followed by inversion in GF(2^8).
        x := cast(u32) n;
        value := (((x << 1) | (x >> 7)) ^ ((x << 3) | (x >> 5)) ^ ((x << 6) | (x >> 2)) ^ 5) & 255;
        inverse: u32 = 1;
        exponent := 254;

        while exponent > 0 {
            if (exponent & 1) != 0 inverse = portable_gf(inverse, value);
            value = portable_gf(value, value);
            exponent >>= 1;
        }

        table[n] = cast(u8) inverse;
    }

    return table;
}

PORTABLE_INVERSE_SBOX :: #run portable_sbox();

portable_aesdec :: (a: *Portable_Block, key: Portable_Block) {
    shifted: Portable_Block;

    for col: 0..3 for row : 0..3 {
        shifted.b[col * 4 + row] = PORTABLE_INVERSE_SBOX[a.b[((col - row + 4) % 4) * 4 + row]];
    }

    for col: 0..3 for row : 0..3 {
        at := col * 4;
        // Inverse MixColumns coefficients rotated for each output row.
        a.b[at + row] = cast(u8) (
            portable_gf(shifted.b[at + row], 14) ^ portable_gf(shifted.b[at + (row + 1) % 4], 11) ^
            portable_gf(shifted.b[at + (row + 2) % 4], 13) ^ portable_gf(shifted.b[at + (row + 3) % 4], 9));
    }

    portable_xor(a, key);
}

portable_mix :: (s: *[8] Portable_Block, lane: int, a: Portable_Block, b: Portable_Block, c: Portable_Block, d: Portable_Block) {
    r1 := lane;
    r2 := (lane + 4) % 8;
    r3 := (lane + 6) % 8;
    r4 := (lane + 1) % 8;
    r5 := (lane + 2) % 8;

    portable_aesdec(*s.*[r1], s.*[r2]);
    portable_add(*s.*[r3], a);
    portable_xor(*s.*[r2], b);
    portable_aesdec(*s.*[r2], s.*[r4]);
    portable_add(*s.*[r5], c);
    portable_xor(*s.*[r4], d);
}

portable_shuffle :: (s: *[8] Portable_Block, lane: int) {
    a := lane;
    b := (lane + 1) % 8;
    c := (lane + 2) % 8;
    d := (lane + 4) % 8;
    e := (lane + 5) % 8;
    f := (lane + 6) % 8;

    portable_aesdec(*s.*[a], s.*[d]);
    portable_add(*s.*[b], s.*[e]);
    portable_xor(*s.*[d], s.*[f]);
    portable_aesdec(*s.*[d], s.*[b]);
    portable_add(*s.*[e], s.*[f]);
    portable_xor(*s.*[b], s.*[c]);
}
