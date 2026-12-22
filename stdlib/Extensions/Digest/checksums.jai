// CRC-32, CRC-32C, CRC-64, Adler-32, FNV-1a and xxHash (32- and 64-bit). None of these resists an attacker; they catch accidents
// and spread keys.

#scope_module

// Eight 256-entry tables per polynomial, built at compile time: table `k` advances a byte through `k` further zero bytes, so
// eight input bytes are folded with eight lookups and no dependency between them but the xor.
CRC32_TABLES: [2048] u32 : #run crc_tables(0xEDB88320);
CRC32C_TABLES: [2048] u32 : #run crc_tables(0x82F63B78);

// The tables of a reflected CRC with the polynomial `reflected`.
crc_tables :: (reflected: u32) -> [2048] u32 {
    tables: [2048] u32;

    for n: 0..255 {
        value := cast(u32) n;

        for 0..7 {
            if (value & 1) != 0 value = (value >> 1) ^ reflected;
            else value >>= 1;
        }

        tables[n] = value;
    }

    for k: 1..7 {
        for n: 0..255 {
            previous := tables[(k - 1) * 256 + n];

            tables[k * 256 + n] = (previous >> 8) ^ tables[previous & 255];
        }
    }

    return tables;
}

// Continues the CRC `value` over `data`, eight bytes at a time. Every index is a byte plus a multiple of 256 below 2048, so
// no bounds check is needed.
crc_update :: (value: u32, tables: *[2048] u32, data: [] u8) -> u32 #no_abc {
    crc := ~value;
    p := data.data;
    count := data.count;
    at := 0;

    while at + 8 <= count {
        a := load32(p + at) ^ crc;
        b := load32(p + at + 4);

        crc = tables.*[1792 + (a & 255)] ^ tables.*[1536 + ((a >> 8) & 255)] ^ tables.*[1280 + ((a >> 16) & 255)] ^ tables.*[1024 + (a >> 24)]
            ^ tables.*[768 + (b & 255)] ^ tables.*[512 + ((b >> 8) & 255)] ^ tables.*[256 + ((b >> 16) & 255)] ^ tables.*[b >> 24];
        at += 8;
    }

    while at < count {
        crc = tables.*[(crc ^ p[at]) & 255] ^ (crc >> 8);
        at += 1;
    }

    return ~crc;
}

// CRC-64/WE: the polynomial 0x42F0E1EBA9EA3693, bits fed high first, start and final xor all ones. Table `k` advances a byte
// through `k` further zero bytes, as for CRC-32.
CRC64_TABLES: [2048] u64 : #run crc64_tables((0x42F0E1EB << 32) | 0xA9EA3693);

crc64_tables :: (polynomial: u64) -> [2048] u64 {
    tables: [2048] u64;
    top: u64 = cast(u64) 1 << 63;

    for n: 0..255 {
        value := (cast(u64) n) << 56;

        for 0..7 {
            if (value & top) != 0 value = (value << 1) ^ polynomial;
            else value <<= 1;
        }

        tables[n] = value;
    }

    for k: 1..7 {
        for n: 0..255 {
            previous := tables[(k - 1) * 256 + n];

            tables[k * 256 + n] = (previous << 8) ^ tables[previous >> 56];
        }
    }

    return tables;
}

// Continues the CRC-64 `value` over `data`, eight bytes at a time.
crc64_update :: (value: u64, data: [] u8) -> u64 #no_abc {
    tables := *CRC64_TABLES;
    crc := ~value;
    p := data.data;
    count := data.count;
    at := 0;

    while at + 8 <= count {
        next: u64;

        for 0..7 {
            index := cast(int) (((crc >> (56 - it * 8)) & 255) ^ p[at + it]);

            next ^= tables.*[(7 - it) * 256 + index];
        }

        crc = next;
        at += 8;
    }

    while at < count {
        crc = (crc << 8) ^ tables.*[(crc >> 56) ^ p[at]];
        at += 1;
    }

    return ~crc;
}

// Continues the Adler-32 `value` over `data`. Sums stay below 2^32 for blocks of up to 5552 bytes, so the modulo runs once
// per block, and 32 bytes at a time are summed without a serial chain: `high` gains 32 times `low` plus each byte weighted by
// its distance from the end of the group.
adler_update :: (value: u32, data: [] u8) -> u32 #no_abc {
    low := value & 0xFFFF;
    high := value >> 16;
    p := data.data;
    count := data.count;
    at := 0;

    while at < count {
        stop := min(at + 5552, count);

        while at + 32 <= stop {
            sum: u32;
            weighted: u32;

            for k: 0..31 {
                byte: u32 = p[at + k];

                sum += byte;
                weighted += byte * cast(u32) (32 - k);
            }

            high += 32 * low + weighted;
            low += sum;
            at += 32;
        }

        while at < stop {
            low += p[at];
            high += low;
            at += 1;
        }

        low %= 65521;
        high %= 65521;
    }

    return (high << 16) | low;
}

FNV_OFFSET_32 :: 0x811C9DC5;
FNV_PRIME_32 :: 0x01000193;
FNV_OFFSET_64 :: (0xCBF29CE4 << 32) | 0x84222325;
FNV_PRIME_64 :: 0x100000001B3;

fnv_update32 :: (value: u32, data: [] u8) -> u32 {
    hash := value;

    for data hash = (hash ^ it) * FNV_PRIME_32;

    return hash;
}

fnv_update64 :: (value: u64, data: [] u8) -> u64 {
    hash := value;

    for data hash = (hash ^ it) * FNV_PRIME_64;

    return hash;
}

XXH32_PRIME1: u32 : 0x9E3779B1;
XXH32_PRIME2: u32 : 0x85EBCA77;
XXH32_PRIME3: u32 : 0xC2B2AE3D;
XXH32_PRIME4: u32 : 0x27D4EB2F;
XXH32_PRIME5: u32 : 0x165667B1;

XXH64_PRIME1: u64 : (0x9E3779B1 << 32) | 0x85EBCA87;
XXH64_PRIME2: u64 : (0xC2B2AE3D << 32) | 0x27D4EB4F;
XXH64_PRIME3: u64 : (0x165667B1 << 32) | 0x9E3779F9;
XXH64_PRIME4: u64 : (0x85EBCA77 << 32) | 0xC2B2AE63;
XXH64_PRIME5: u64 : (0x27D4EB2F << 32) | 0x165667C5;

// Little-endian reads. On x86-64 and Arm64 (little-endian, and fine with unaligned reads) they are one load; elsewhere they
// are built from bytes, so the result never depends on the machine. No pointer check: every caller reads inside the bytes it
// was given, and a check on each word is a third of the work of a short hash.
load32 :: inline (at: *u8) -> u32 #no_abc {
    #if CPU == .X64 || CPU == .ARM64 return (cast(*u32) at).*;

    return cast(u32) at[0] | ((cast(u32) at[1]) << 8) | ((cast(u32) at[2]) << 16) | ((cast(u32) at[3]) << 24);
}

load64 :: inline (at: *u8) -> u64 #no_abc {
    #if CPU == .X64 || CPU == .ARM64 return (cast(*u64) at).*;

    return cast(u64) load32(at) | ((cast(u64) load32(at + 4)) << 32);
}

rotate_left64 :: inline (value: u64, count: u64) -> u64 {
    return (value << count) | (value >> (64 - count));
}

xxh32_start :: (e: *Engine) {
    seed := cast,trunc(u32) e.seed;

    e.words32[0] = seed + XXH32_PRIME1 + XXH32_PRIME2;
    e.words32[1] = seed + XXH32_PRIME2;
    e.words32[2] = seed;
    e.words32[3] = seed - XXH32_PRIME1;
}

xxh32_round :: inline (accumulator: u32, input: u32) -> u32 {
    return rotate_left32(accumulator + input * XXH32_PRIME2, 13) * XXH32_PRIME1;
}

xxh32_block :: (e: *Engine, block: *u8) {
    for 0..3 e.words32[it] = xxh32_round(e.words32[it], load32(block + it * 4));
}

xxh32_finish :: (e: *Engine) -> u32 {
    hash: u32;

    if e.total_bytes >= 16 {
        hash = rotate_left32(e.words32[0], 1) + rotate_left32(e.words32[1], 7) + rotate_left32(e.words32[2], 12) + rotate_left32(e.words32[3], 18);
    } else {
        hash = cast,trunc(u32) e.seed + XXH32_PRIME5;
    }

    hash += cast,trunc(u32) e.total_bytes;

    at := 0;

    while e.pending_count - at >= 4 {
        hash = rotate_left32(hash + load32(e.pending.data + at) * XXH32_PRIME3, 17) * XXH32_PRIME4;
        at += 4;
    }

    while at < e.pending_count {
        hash = rotate_left32(hash + cast(u32) e.pending[at] * XXH32_PRIME5, 11) * XXH32_PRIME1;
        at += 1;
    }

    hash ^= hash >> 15;
    hash *= XXH32_PRIME2;
    hash ^= hash >> 13;
    hash *= XXH32_PRIME3;
    hash ^= hash >> 16;

    return hash;
}

xxh64_start :: (e: *Engine) {
    e.words64[0] = e.seed + XXH64_PRIME1 + XXH64_PRIME2;
    e.words64[1] = e.seed + XXH64_PRIME2;
    e.words64[2] = e.seed;
    e.words64[3] = e.seed - XXH64_PRIME1;
}

xxh64_round :: inline (accumulator: u64, input: u64) -> u64 {
    return rotate_left64(accumulator + input * XXH64_PRIME2, 31) * XXH64_PRIME1;
}

xxh64_merge :: inline (hash: u64, lane: u64) -> u64 {
    return (hash ^ xxh64_round(0, lane)) * XXH64_PRIME1 + XXH64_PRIME4;
}

xxh64_block :: (e: *Engine, block: *u8) {
    for 0..3 e.words64[it] = xxh64_round(e.words64[it], load64(block + it * 8));
}

xxh64_finish :: (e: *Engine) -> u64 {
    hash: u64;

    if e.total_bytes >= 32 hash = xxh64_converge(e.words64[0], e.words64[1], e.words64[2], e.words64[3]);
    else hash = e.seed + XXH64_PRIME5;

    return xxh64_tail(hash + e.total_bytes, e.pending.data, e.pending_count);
}

// The four lanes of a long input folded into one value.
xxh64_converge :: (v1: u64, v2: u64, v3: u64, v4: u64) -> u64 {
    hash := rotate_left64(v1, 1) + rotate_left64(v2, 7) + rotate_left64(v3, 12) + rotate_left64(v4, 18);

    hash = xxh64_merge(hash, v1);
    hash = xxh64_merge(hash, v2);
    hash = xxh64_merge(hash, v3);

    return xxh64_merge(hash, v4);
}

// The last (fewer than 32) bytes and the final mixing.
xxh64_tail :: (start: u64, bytes: *u8, count: int) -> u64 {
    hash := start;
    at := 0;

    while count - at >= 8 {
        hash = rotate_left64(hash ^ xxh64_round(0, load64(bytes + at)), 27) * XXH64_PRIME1 + XXH64_PRIME4;
        at += 8;
    }

    if count - at >= 4 {
        hash = rotate_left64(hash ^ ((cast(u64) load32(bytes + at)) * XXH64_PRIME1), 23) * XXH64_PRIME2 + XXH64_PRIME3;
        at += 4;
    }

    while at < count {
        hash = rotate_left64(hash ^ ((cast(u64) bytes[at]) * XXH64_PRIME5), 11) * XXH64_PRIME1;
        at += 1;
    }

    hash ^= hash >> 33;
    hash *= XXH64_PRIME2;
    hash ^= hash >> 29;
    hash *= XXH64_PRIME3;
    hash ^= hash >> 32;

    return hash;
}

// XXH64 of bytes held whole, without the state and the copies a running computation needs.
xxh64_oneshot :: (data: [] u8, seed: u64) -> u64 {
    count := data.count;
    at := 0;
    hash: u64;

    if count >= 32 {
        v1 := seed + XXH64_PRIME1 + XXH64_PRIME2;
        v2 := seed + XXH64_PRIME2;
        v3 := seed;
        v4 := seed - XXH64_PRIME1;

        while count - at >= 32 {
            v1 = xxh64_round(v1, load64(data.data + at));
            v2 = xxh64_round(v2, load64(data.data + at + 8));
            v3 = xxh64_round(v3, load64(data.data + at + 16));
            v4 = xxh64_round(v4, load64(data.data + at + 24));
            at += 32;
        }

        hash = xxh64_converge(v1, v2, v3, v4);
    } else {
        hash = seed + XXH64_PRIME5;
    }

    return xxh64_tail(hash + cast(u64) count, data.data + at, count - at);
}
