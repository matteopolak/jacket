// SHA-1 and SHA-2 (FIPS 180-4), in plain Jai. They have no branch or table lookup that depends on the data, so this code
// runs in constant time, and it runs on every target.

#scope_module

rotate_left32 :: inline (value: u32, count: u32) -> u32 {
    return (value << count) | (value >> (32 - count));
}

rotate_right32 :: inline (value: u32, count: u32) -> u32 {
    return (value >> count) | (value << (32 - count));
}

rotate_right64 :: inline (value: u64, count: u64) -> u64 {
    return (value >> count) | (value << (64 - count));
}

sha1_start :: (e: *Engine) {
    e.words32[0] = 0x67452301;
    e.words32[1] = 0xEFCDAB89;
    e.words32[2] = 0x98BADCFE;
    e.words32[3] = 0x10325476;
    e.words32[4] = 0xC3D2E1F0;
}

sha1_block :: (e: *Engine, block: *u8) {
    schedule: [80] u32;

    for i: 0..15 {
        schedule[i] = ((cast(u32) block[i * 4]) << 24) | ((cast(u32) block[i * 4 + 1]) << 16) | ((cast(u32) block[i * 4 + 2]) << 8) | cast(u32) block[i * 4 + 3];
    }

    for i: 16..79 schedule[i] = rotate_left32(schedule[i - 3] ^ schedule[i - 8] ^ schedule[i - 14] ^ schedule[i - 16], 1);

    a := e.words32[0];
    b := e.words32[1];
    c := e.words32[2];
    d := e.words32[3];
    f := e.words32[4];

    for i: 0..79 {
        mix: u32;
        constant: u32;

        if i < 20 {
            mix = (b & c) | (~b & d);
            constant = 0x5A827999;
        } else if i < 40 {
            mix = b ^ c ^ d;
            constant = 0x6ED9EBA1;
        } else if i < 60 {
            mix = (b & c) | (b & d) | (c & d);
            constant = 0x8F1BBCDC;
        } else {
            mix = b ^ c ^ d;
            constant = 0xCA62C1D6;
        }

        next := rotate_left32(a, 5) + mix + f + constant + schedule[i];

        f = d;
        d = c;
        c = rotate_left32(b, 30);
        b = a;
        a = next;
    }

    e.words32[0] += a;
    e.words32[1] += b;
    e.words32[2] += c;
    e.words32[3] += d;
    e.words32[4] += f;
}

sha256_start :: (e: *Engine, short: bool) {
    e.words32 = ifx short then SHA224_START else SHA256_START;
}

sha256_block :: (e: *Engine, block: *u8) {
    schedule: [64] u32;

    for i: 0..15 {
        schedule[i] = ((cast(u32) block[i * 4]) << 24) | ((cast(u32) block[i * 4 + 1]) << 16) | ((cast(u32) block[i * 4 + 2]) << 8) | cast(u32) block[i * 4 + 3];
    }

    for i: 16..63 {
        low := schedule[i - 15];
        high := schedule[i - 2];
        small0 := rotate_right32(low, 7) ^ rotate_right32(low, 18) ^ (low >> 3);
        small1 := rotate_right32(high, 17) ^ rotate_right32(high, 19) ^ (high >> 10);

        schedule[i] = schedule[i - 16] + small0 + schedule[i - 7] + small1;
    }

    v := e.words32;

    for i: 0..63 {
        big1 := rotate_right32(v[4], 6) ^ rotate_right32(v[4], 11) ^ rotate_right32(v[4], 25);
        choose := (v[4] & v[5]) ^ (~v[4] & v[6]);
        first := v[7] + big1 + choose + SHA256_ROUNDS[i] + schedule[i];
        big0 := rotate_right32(v[0], 2) ^ rotate_right32(v[0], 13) ^ rotate_right32(v[0], 22);
        majority := (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
        second := big0 + majority;

        v[7] = v[6];
        v[6] = v[5];
        v[5] = v[4];
        v[4] = v[3] + first;
        v[3] = v[2];
        v[2] = v[1];
        v[1] = v[0];
        v[0] = first + second;
    }

    for 0..7 e.words32[it] += v[it];
}

sha512_start :: (e: *Engine, which: Algorithm) {
    if which == {
        case .SHA384; e.words64 = SHA384_START;
        case .SHA512_256; e.words64 = SHA512_256_START;
        case; e.words64 = SHA512_START;
    }
}

sha512_block :: (e: *Engine, block: *u8) {
    schedule: [80] u64;

    for i: 0..15 {
        word: u64;
        for byte: 0..7 word = (word << 8) | cast(u64) block[i * 8 + byte];
        schedule[i] = word;
    }

    for i: 16..79 {
        low := schedule[i - 15];
        high := schedule[i - 2];
        small0 := rotate_right64(low, 1) ^ rotate_right64(low, 8) ^ (low >> 7);
        small1 := rotate_right64(high, 19) ^ rotate_right64(high, 61) ^ (high >> 6);

        schedule[i] = schedule[i - 16] + small0 + schedule[i - 7] + small1;
    }

    v := e.words64;

    for i: 0..79 {
        big1 := rotate_right64(v[4], 14) ^ rotate_right64(v[4], 18) ^ rotate_right64(v[4], 41);
        choose := (v[4] & v[5]) ^ (~v[4] & v[6]);
        first := v[7] + big1 + choose + SHA512_ROUNDS[i] + schedule[i];
        big0 := rotate_right64(v[0], 28) ^ rotate_right64(v[0], 34) ^ rotate_right64(v[0], 39);
        majority := (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
        second := big0 + majority;

        v[7] = v[6];
        v[6] = v[5];
        v[5] = v[4];
        v[4] = v[3] + first;
        v[3] = v[2];
        v[2] = v[1];
        v[1] = v[0];
        v[0] = first + second;
    }

    for 0..7 e.words64[it] += v[it];
}
