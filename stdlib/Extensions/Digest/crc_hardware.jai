// CRC-32C on the processor's `crc32` instruction, which x86-64 has from SSE4.2. The tables of
// `checksums.jai` do the same work at compile time and on every other processor.

#scope_module

// Continues the CRC-32C `value` over `data`.
crc32c_update :: (value: u32, data: [] u8) -> u32 {
    #if CPU == .X64 {
        if !#compile_time && SIMD.cpu_features().sse42 return crc32c_instruction(value, data);
    }

    return crc_update(value, *CRC32C_TABLES, data);
}

#scope_file

SIMD :: #import "Extensions/SIMD";

#if CPU == .X64 {
    // Eight bytes a step, then one at a time.
    crc32c_instruction :: (value: u32, data: [] u8) -> u32 #no_abc {
        crc := cast(u64) ~value;
        p := data.data;
        at := 0;

        while at + 8 <= data.count {
            word := load64(p + at);

            #asm SSE4_2 { crc32.q crc, word; }
            at += 8;
        }

        while at < data.count {
            byte := p[at];

            #asm SSE4_2 { crc32.b crc, byte; }
            at += 1;
        }

        return ~(cast,trunc(u32) crc);
    }
}
