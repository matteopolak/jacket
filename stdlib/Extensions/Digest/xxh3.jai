// XXH3, the 64-bit form with seed 0 and the default secret, written from the published algorithm description. It is a
// one-shot over bytes held whole. The five size classes (up to 3, 4 to 8, 9 to 16, 17 to 128, 129 to 240 bytes) are
// constant-time; anything longer runs the stripe loop.

XXH3_SECRET: [192] u8 : u8.[
    0xB8, 0xFE, 0x6C, 0x39, 0x23, 0xA4, 0x4B, 0xBE, 0x7C, 0x01, 0x81, 0x2C, 0xF7, 0x21, 0xAD, 0x1C,
    0xDE, 0xD4, 0x6D, 0xE9, 0x83, 0x90, 0x97, 0xDB, 0x72, 0x40, 0xA4, 0xA4, 0xB7, 0xB3, 0x67, 0x1F,
    0xCB, 0x79, 0xE6, 0x4E, 0xCC, 0xC0, 0xE5, 0x78, 0x82, 0x5A, 0xD0, 0x7D, 0xCC, 0xFF, 0x72, 0x21,
    0xB8, 0x08, 0x46, 0x74, 0xF7, 0x43, 0x24, 0x8E, 0xE0, 0x35, 0x90, 0xE6, 0x81, 0x3A, 0x26, 0x4C,
    0x3C, 0x28, 0x52, 0xBB, 0x91, 0xC3, 0x00, 0xCB, 0x88, 0xD0, 0x65, 0x8B, 0x1B, 0x53, 0x2E, 0xA3,
    0x71, 0x64, 0x48, 0x97, 0xA2, 0x0D, 0xF9, 0x4E, 0x38, 0x19, 0xEF, 0x46, 0xA9, 0xDE, 0xAC, 0xD8,
    0xA8, 0xFA, 0x76, 0x3F, 0xE3, 0x9C, 0x34, 0x3F, 0xF9, 0xDC, 0xBB, 0xC7, 0xC7, 0x0B, 0x4F, 0x1D,
    0x8A, 0x51, 0xE0, 0x4B, 0xCD, 0xB4, 0x59, 0x31, 0xC8, 0x9F, 0x7E, 0xC9, 0xD9, 0x78, 0x73, 0x64,
    0xEA, 0xC5, 0xAC, 0x83, 0x34, 0xD3, 0xEB, 0xC3, 0xC5, 0x81, 0xA0, 0xFF, 0xFA, 0x13, 0x63, 0xEB,
    0x17, 0x0D, 0xDD, 0x51, 0xB7, 0xF0, 0xDA, 0x49, 0xD3, 0x16, 0x55, 0x26, 0x29, 0xD4, 0x68, 0x9E,
    0x2B, 0x16, 0xBE, 0x58, 0x7D, 0x47, 0xA1, 0xFC, 0x8F, 0xF8, 0xB8, 0xD1, 0x7A, 0xD0, 0x31, 0xCE,
    0x45, 0xCB, 0x3A, 0x8F, 0x95, 0x16, 0x04, 0x28, 0xAF, 0xD7, 0xFB, 0xCA, 0xBB, 0x4B, 0x40, 0x7E,
];

XXH3_MX1: u64 : 0x165667919E3779F9;
XXH3_MX2: u64 : 0x9FB21C651E98DF25;
XXH3_P32_1: u64 : 0x9E3779B1;
XXH3_P32_2: u64 : 0x85EBCA77;
XXH3_P32_3: u64 : 0xC2B2AE3D;

// The high and low halves of a 64 by 64 bit product, xored together.
xxh3_fold :: inline (a: u64, b: u64) -> u64 {
    a_low := a & 0xFFFFFFFF;
    a_high := a >> 32;
    b_low := b & 0xFFFFFFFF;
    b_high := b >> 32;

    low_low := a_low * b_low;
    cross_1 := a_high * b_low + (low_low >> 32);
    cross_2 := a_low * b_high + (cross_1 & 0xFFFFFFFF);

    high := a_high * b_high + (cross_1 >> 32) + (cross_2 >> 32);
    low := (cross_2 << 32) | (low_low & 0xFFFFFFFF);

    return high ^ low;
}

xxh3_secret64 :: inline (at: int) -> u64 {
    return load64(XXH3_SECRET.data + at);
}

xxh3_secret32 :: inline (at: int) -> u64 {
    return cast(u64) load32(XXH3_SECRET.data + at);
}

xxh3_avalanche :: inline (value: u64) -> u64 {
    h := value ^ (value >> 37);
    h *= XXH3_MX1;

    return h ^ (h >> 32);
}

xxh3_avalanche_small :: inline (value: u64) -> u64 {
    h := value ^ (value >> 33);
    h *= XXH64_PRIME2;
    h ^= h >> 29;
    h *= XXH64_PRIME3;

    return h ^ (h >> 32);
}

xxh3_mix16 :: inline (at: *u8, secret: int) -> u64 {
    return xxh3_fold(load64(at) ^ xxh3_secret64(secret), load64(at + 8) ^ xxh3_secret64(secret + 8));
}

xxh3_swap64 :: inline (value: u64) -> u64 {
    h := ((value >> 8) & 0x00FF00FF00FF00FF) | ((value & 0x00FF00FF00FF00FF) << 8);
    h = ((h >> 16) & 0x0000FFFF0000FFFF) | ((h & 0x0000FFFF0000FFFF) << 16);

    return (h >> 32) | (h << 32);
}

xxh3_oneshot :: (data: [] u8) -> u64 {
    count := data.count;
    bytes := data.data;
    length := cast(u64) count;

    if count == 0 return xxh3_avalanche_small(xxh3_secret64(56) ^ xxh3_secret64(64));

    if count <= 3 {
        first := cast(u32) bytes[0];
        middle := cast(u32) bytes[count >> 1];
        last := cast(u32) bytes[count - 1];
        combined := (first << 16) | (middle << 24) | last | ((cast(u32) count) << 8);

        return xxh3_avalanche_small(cast(u64) combined ^ (xxh3_secret32(0) ^ xxh3_secret32(4)));
    }

    if count <= 8 {
        head := cast(u64) load32(bytes);
        tail := cast(u64) load32(bytes + count - 4);
        keyed := (tail + (head << 32)) ^ (xxh3_secret64(8) ^ xxh3_secret64(16));

        h := keyed ^ rotate_left64(keyed, 49) ^ rotate_left64(keyed, 24);
        h *= XXH3_MX2;
        h ^= (h >> 35) + length;
        h *= XXH3_MX2;

        return h ^ (h >> 28);
    }

    if count <= 16 {
        low := load64(bytes) ^ (xxh3_secret64(24) ^ xxh3_secret64(32));
        high := load64(bytes + count - 8) ^ (xxh3_secret64(40) ^ xxh3_secret64(48));

        return xxh3_avalanche(length + xxh3_swap64(low) + high + xxh3_fold(low, high));
    }

    if count <= 128 {
        total := length * XXH64_PRIME1;
        pair := (count - 1) / 32;

        while pair >= 0 {
            total += xxh3_mix16(bytes + 16 * pair, 32 * pair);
            total += xxh3_mix16(bytes + count - 16 * (pair + 1), 32 * pair + 16);
            pair -= 1;
        }

        return xxh3_avalanche(total);
    }

    if count <= 240 {
        total := length * XXH64_PRIME1;

        for 0..7 total += xxh3_mix16(bytes + 16 * it, 16 * it);

        total = xxh3_avalanche(total);

        tail := xxh3_mix16(bytes + count - 16, 136 - 17);

        for 8..count / 16 - 1 tail += xxh3_mix16(bytes + 16 * it, 16 * (it - 8) + 3);

        return xxh3_avalanche(total + tail);
    }

    return xxh3_long(bytes, count);
}

xxh3_stripe :: (lanes: *[8] u64, at: *u8, secret: int) {
    for lane: 0..7 {
        value := load64(at + 8 * lane);
        key := value ^ xxh3_secret64(secret + 8 * lane);

        lanes.*[lane ^ 1] += value;
        lanes.*[lane] += (key & 0xFFFFFFFF) * (key >> 32);
    }
}

xxh3_long :: (bytes: *u8, count: int) -> u64 {
    lanes: [8] u64 = .[XXH3_P32_3, XXH64_PRIME1, XXH64_PRIME2, XXH64_PRIME3, XXH64_PRIME4, XXH3_P32_2, XXH64_PRIME5, XXH3_P32_1];

    stripes_per_block := (192 - 64) / 8;
    block_length := 64 * stripes_per_block;
    blocks := (count - 1) / block_length;

    for block: 0..blocks - 1 {
        for stripe: 0..stripes_per_block - 1 xxh3_stripe(*lanes, bytes + block * block_length + 64 * stripe, 8 * stripe);

        for lane: 0..7 {
            scrambled := lanes[lane] ^ (lanes[lane] >> 47) ^ xxh3_secret64(192 - 64 + 8 * lane);
            lanes[lane] = scrambled * XXH3_P32_1;
        }
    }

    remaining := ((count - 1) - block_length * blocks) / 64;

    for stripe: 0..remaining - 1 xxh3_stripe(*lanes, bytes + blocks * block_length + 64 * stripe, 8 * stripe);

    xxh3_stripe(*lanes, bytes + count - 64, 192 - 64 - 7);

    total := cast(u64) count * XXH64_PRIME1;

    for pair: 0..3 total += xxh3_fold(lanes[2 * pair] ^ xxh3_secret64(11 + 16 * pair), lanes[2 * pair + 1] ^ xxh3_secret64(11 + 16 * pair + 8));

    return xxh3_avalanche(total);
}
