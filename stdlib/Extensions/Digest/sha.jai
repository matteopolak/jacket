// SHA-1 and SHA-2 (FIPS 180-4), in plain Jai. They have no branch or table lookup that depends on the data, so this code
// runs in constant time, and it runs on every target.

#scope_module

rotate_left32 :: inline (value: u32, count: u32) -> u32 {
    return (value << count) | (value >> (32 - count));
}

sha1_start :: (e: *Engine) {
    e.words32[0] = 0x67452301;
    e.words32[1] = 0xEFCDAB89;
    e.words32[2] = 0x98BADCFE;
    e.words32[3] = 0x10325476;
    e.words32[4] = 0xC3D2E1F0;
}

// The rotations in the block procedures are written out where they are used: the compile-time interpreter
// runs each call of a rotation as a call, and a block has hundreds of them. The schedule is read through a
// pointer for the same reason, as an index into the array is a bounds check.
sha1_block :: (state: *Engine, block: *u8) {
    schedule: [80] u32;
    w := *schedule[0];

    for i: 0..15 {
        w[i] = ((cast(u32) block[i * 4]) << 24) | ((cast(u32) block[i * 4 + 1]) << 16) | ((cast(u32) block[i * 4 + 2]) << 8) | cast(u32) block[i * 4 + 3];
    }

    for i: 16..79 {
        mixed := w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16];

        w[i] = (mixed << 1) | (mixed >> 31);
    }

    a := state.words32[0];
    b := state.words32[1];
    c := state.words32[2];
    d := state.words32[3];
    f := state.words32[4];

    for i: 0..79 {
        mix: u32;
        constant: u32;

        if i < 20 {
            mix = d ^ (b & (c ^ d));
            constant = 0x5A827999;
        } else if i < 40 {
            mix = b ^ c ^ d;
            constant = 0x6ED9EBA1;
        } else if i < 60 {
            mix = (b & c) | (d & (b | c));
            constant = 0x8F1BBCDC;
        } else {
            mix = b ^ c ^ d;
            constant = 0xCA62C1D6;
        }

        next := ((a << 5) | (a >> 27)) + mix + f + constant + w[i];

        f = d;
        d = c;
        c = (b << 30) | (b >> 2);
        b = a;
        a = next;
    }

    state.words32[0] += a;
    state.words32[1] += b;
    state.words32[2] += c;
    state.words32[3] += d;
    state.words32[4] += f;
}

sha256_start :: (e: *Engine, short: bool) {
    e.words32 = ifx short then SHA224_START else SHA256_START;
}

sha256_block :: (state: *Engine, block: *u8) {
    schedule: [64] u32;
    w := *schedule[0];
    rounds := *SHA256_ROUNDS[0];

    for i: 0..15 {
        w[i] = ((cast(u32) block[i * 4]) << 24) | ((cast(u32) block[i * 4 + 1]) << 16) | ((cast(u32) block[i * 4 + 2]) << 8) | cast(u32) block[i * 4 + 3];
    }

    for i: 16..63 {
        low := w[i - 15];
        high := w[i - 2];
        small0 := ((low >> 7) | (low << 25)) ^ ((low >> 18) | (low << 14)) ^ (low >> 3);
        small1 := ((high >> 17) | (high << 15)) ^ ((high >> 19) | (high << 13)) ^ (high >> 10);

        w[i] = w[i - 16] + small0 + w[i - 7] + small1;
    }

    a := state.words32[0];
    b := state.words32[1];
    c := state.words32[2];
    d := state.words32[3];
    e := state.words32[4];
    f := state.words32[5];
    g := state.words32[6];
    h := state.words32[7];

    for i: 0..63 {
        big1 := ((e >> 6) | (e << 26)) ^ ((e >> 11) | (e << 21)) ^ ((e >> 25) | (e << 7));
        choose := g ^ (e & (f ^ g));
        first := h + big1 + choose + rounds[i] + w[i];
        big0 := ((a >> 2) | (a << 30)) ^ ((a >> 13) | (a << 19)) ^ ((a >> 22) | (a << 10));
        majority := (a & b) ^ (c & (a ^ b));

        h = g;
        g = f;
        f = e;
        e = d + first;
        d = c;
        c = b;
        b = a;
        a = first + big0 + majority;
    }

    state.words32[0] += a;
    state.words32[1] += b;
    state.words32[2] += c;
    state.words32[3] += d;
    state.words32[4] += e;
    state.words32[5] += f;
    state.words32[6] += g;
    state.words32[7] += h;
}

sha512_start :: (e: *Engine, which: Algorithm) {
    if which == {
        case .SHA384; e.words64 = SHA384_START;
        case .SHA512_256; e.words64 = SHA512_256_START;
        case; e.words64 = SHA512_START;
    }
}

sha512_block :: (state: *Engine, block: *u8) {
    schedule: [80] u64;
    w := *schedule[0];
    rounds := *SHA512_ROUNDS[0];

    for i: 0..15 {
        word: u64;
        for byte: 0..7 word = (word << 8) | cast(u64) block[i * 8 + byte];
        w[i] = word;
    }

    for i: 16..79 {
        low := w[i - 15];
        high := w[i - 2];
        small0 := ((low >> 1) | (low << 63)) ^ ((low >> 8) | (low << 56)) ^ (low >> 7);
        small1 := ((high >> 19) | (high << 45)) ^ ((high >> 61) | (high << 3)) ^ (high >> 6);

        w[i] = w[i - 16] + small0 + w[i - 7] + small1;
    }

    a := state.words64[0];
    b := state.words64[1];
    c := state.words64[2];
    d := state.words64[3];
    e := state.words64[4];
    f := state.words64[5];
    g := state.words64[6];
    h := state.words64[7];

    for i: 0..79 {
        big1 := ((e >> 14) | (e << 50)) ^ ((e >> 18) | (e << 46)) ^ ((e >> 41) | (e << 23));
        choose := g ^ (e & (f ^ g));
        first := h + big1 + choose + rounds[i] + w[i];
        big0 := ((a >> 28) | (a << 36)) ^ ((a >> 34) | (a << 30)) ^ ((a >> 39) | (a << 25));
        majority := (a & b) ^ (c & (a ^ b));

        h = g;
        g = f;
        f = e;
        e = d + first;
        d = c;
        c = b;
        b = a;
        a = first + big0 + majority;
    }

    state.words64[0] += a;
    state.words64[1] += b;
    state.words64[2] += c;
    state.words64[3] += d;
    state.words64[4] += e;
    state.words64[5] += f;
    state.words64[6] += g;
    state.words64[7] += h;
}
