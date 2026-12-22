// One set of procedures for every algorithm: start, feed, finish.

#scope_module

engine_start :: (algorithm: Algorithm, seed: u64) -> Engine {
    e: Engine;

    e.algorithm = algorithm;
    e.seed = seed;

    if algorithm == {
        case .MD5; md5_start(*e);
        case .SHA1; sha1_start(*e);
        case .SHA224; sha256_start(*e, true);
        case .SHA256; sha256_start(*e, false);
        case .SHA384; sha512_start(*e, .SHA384);
        case .SHA512; sha512_start(*e, .SHA512);
        case .SHA512_256; sha512_start(*e, .SHA512_256);
        case .CRC32; e.words32[0] = cast,trunc(u32) seed;
        case .CRC32C; e.words32[0] = cast,trunc(u32) seed;
        case .CRC64; e.words64[0] = seed;
        case .ADLER32; e.words32[0] = ifx seed == 0 then cast(u32) 1 else cast,trunc(u32) seed;
        case .XXH32; xxh32_start(*e);
        case .XXH64; xxh64_start(*e);
        case .FNV1A_32; e.words32[0] = ifx seed == 0 then cast(u32) FNV_OFFSET_32 else cast,trunc(u32) seed;
        case .FNV1A_64; e.words64[0] = ifx seed == 0 then cast(u64) FNV_OFFSET_64 else seed;
    }

    return e;
}

process_block :: (e: *Engine, block: *u8) {
    if e.algorithm == {
        case .MD5; md5_block(e, block);
        case .SHA1; sha1_block(e, block);
        case .SHA224; sha256_block(e, block);
        case .SHA256; sha256_block(e, block);
        case .SHA384; sha512_block(e, block);
        case .SHA512; sha512_block(e, block);
        case .SHA512_256; sha512_block(e, block);
        case .XXH32; xxh32_block(e, block);
        case .XXH64; xxh64_block(e, block);
        case; // The byte-at-a-time algorithms have no blocks.
    }
}

// Feeds whole blocks to the algorithm and keeps the rest; does not count the bytes.
feed :: (e: *Engine, data: [] u8) {
    size := block_size(e.algorithm);
    at := 0;

    if e.pending_count > 0 {
        take := min(size - e.pending_count, data.count);

        memcpy(e.pending.data + e.pending_count, data.data, take);
        e.pending_count += take;
        at = take;

        if e.pending_count < size return;

        process_block(e, e.pending.data);
        e.pending_count = 0;
    }

    while data.count - at >= size {
        process_block(e, data.data + at);
        at += size;
    }

    rest := data.count - at;

    if rest > 0 {
        memcpy(e.pending.data, data.data + at, rest);
        e.pending_count = rest;
    }
}

engine_update :: (e: *Engine, data: [] u8) {
    e.total_bytes += cast(u64) data.count;

    if e.algorithm == {
        case .CRC32; e.words32[0] = crc_update(e.words32[0], *CRC32_TABLES, data);
        case .CRC32C; e.words32[0] = crc_update(e.words32[0], *CRC32C_TABLES, data);
        case .CRC64; e.words64[0] = crc64_update(e.words64[0], data);
        case .ADLER32; e.words32[0] = adler_update(e.words32[0], data);
        case .FNV1A_32; e.words32[0] = fnv_update32(e.words32[0], data);
        case .FNV1A_64; e.words64[0] = fnv_update64(e.words64[0], data);
        case; feed(e, data);
    }
}

store_big32 :: (out: *u8, value: u32) {
    for 0..3 out[it] = cast,trunc(u8) (value >> ((3 - it) * 8));
}

store_big64 :: (out: *u8, value: u64) {
    for 0..7 out[it] = cast,trunc(u8) (value >> ((7 - it) * 8));
}

// Ends the computation and writes `digest_size` bytes to `out`.
engine_finish :: (e: *Engine, out: *u8) {
    algorithm := e.algorithm;

    if algorithm == {
        case .CRC32; #through;
        case .CRC32C; #through;
        case .ADLER32; #through;
        case .FNV1A_32; store_big32(out, e.words32[0]);
        case .CRC64; store_big64(out, e.words64[0]);
        case .FNV1A_64; store_big64(out, e.words64[0]);
        case .XXH32; store_big32(out, xxh32_finish(e));
        case .XXH64; store_big64(out, xxh64_finish(e));
        case; finish_padded(e, out);
    }
}

finish_padded :: (e: *Engine, out: *u8) {
    size := block_size(e.algorithm);
    little := e.algorithm == .MD5;
    wide := size == 128;
    bit_count := e.total_bytes * 8;
    padding: [144] u8;

    padding[0] = 0x80;

    // Zeros up to the last 8 bytes of the block (16 for the wide ones), then the length in bits.
    length_bytes := ifx wide then 16 else 8;
    pad := size - length_bytes - e.pending_count;

    if pad <= 0 pad += size;

    for 0..7 {
        if little padding[pad + it] = cast,trunc(u8) (bit_count >> (it * 8));
        else padding[pad + length_bytes - 1 - it] = cast,trunc(u8) (bit_count >> (it * 8));
    }

    feed(e, .{ pad + length_bytes, padding.data });

    if e.algorithm == {
        case .MD5;
            for 0..15 out[it] = cast,trunc(u8) (e.words32[it / 4] >> ((it % 4) * 8));
        case .SHA1;
            for 0..4 store_big32(out + it * 4, e.words32[it]);
        case .SHA224;
            for 0..6 store_big32(out + it * 4, e.words32[it]);
        case .SHA256;
            for 0..7 store_big32(out + it * 4, e.words32[it]);
        case .SHA384;
            for 0..5 store_big64(out + it * 8, e.words64[it]);
        case .SHA512;
            for 0..7 store_big64(out + it * 8, e.words64[it]);
        case .SHA512_256;
            for 0..3 store_big64(out + it * 8, e.words64[it]);
        case;
            // Only the padded algorithms get here.
    }
}
