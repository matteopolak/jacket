#scope_export
// Lane readers and the mixing steps of the Meow hash, written on `#asm` vector registers.
//
// Parameters `h0` to `h7` are the eight state registers.

// Reads 64-bit lane `INDEX` (0 or 1) of a 128-bit register.
//
// ```jai,ignore
// low := MeowU64From(hash, 0);
// ```
// Sources: [@gufnz/jaimodules-jai_parser, service/digest.jai:42], [@gmoshkin/dotfiles, jai/pageview.jai:8929], [@fda0/treasure, src/shared/base_hash.jai:9]
MeowU64From :: (value: reg, $INDEX: s64) -> u64 #expand {
    result: u64;
    #assert INDEX >= 0 && INDEX < 2;
    #asm { pextrq result, value, INDEX; }
    return result;
}

// Reads 32-bit lane `INDEX` (0 to 3) of a 128-bit register.
MeowU32From :: (value: reg, $INDEX: s64) -> u32 #expand {
    result: u32;
    #assert INDEX >= 0 && INDEX < 4;
    #asm { pextrd result, value, INDEX; }
    return result;
}

// Writes `label` and the eight state registers as two 64-bit lanes each, one register per line.
MEOW_DUMP_STATE :: (label: string, h0: reg, h1: reg, h2: reg, h3: reg, h4: reg, h5: reg, h6: reg, h7: reg) #expand {
    lanes: [16] u64;
    out := lanes.data;

    #asm {
        movdqu.x [out], h0;
        movdqu.x [out + 16], h1;
        movdqu.x [out + 32], h2;
        movdqu.x [out + 48], h3;
        movdqu.x [out + 64], h4;
        movdqu.x [out + 80], h5;
        movdqu.x [out + 96], h6;
        movdqu.x [out + 112], h7;
    }

    B.print("%\n", label);
    for 0..7 B.print("%: % %\n", it, lanes[it * 2], lanes[it * 2 + 1]);
}

// One mixing step on registers: `i1` to `i4` hold the input vectors.
MEOW_MIX_REG :: (r1: reg, r2: reg, r3: reg, r4: reg, r5: reg, i1: reg, i2: reg, i3: reg, i4: reg) #expand {
    #asm {
        aesdec r1, r2;
        paddq r3, i1;
        pxor r2, i2;
        aesdec r2, r4;
        paddq r5, i3;
        pxor r4, i4;
    }
}

// One mixing step that reads its four input vectors from `Source + Offset`, at byte offsets 15, 0, 1 and 16.
MEOW_MIX :: (r1: reg, r2: reg, r3: reg, r4: reg, r5: reg, Source: *u8, $Offset: s64) #expand {
    base := Source + Offset;
    p15 := base + 15;
    p1 := base + 1;
    p16 := base + 16;

    #asm {
        movdqu.x i1:, [p15];
        movdqu.x i2:, [base];
        movdqu.x i3:, [p1];
        movdqu.x i4:, [p16];
    }

    MEOW_MIX_REG(r1, r2, r3, r4, r5, i1, i2, i3, i4);
}

// The finishing round: folds six state registers into one another.
MEOW_SHUFFLE :: (r1: reg, r2: reg, r3: reg, r4: reg, r5: reg, r6: reg) #expand {
    #asm {
        aesdec r1, r4;
        paddq r2, r5;
        pxor r4, r6;
        aesdec r4, r2;
        paddq r5, r6;
        pxor r2, r3;
    }
}

// Loads the seed into the eight state registers.
// Sources: [@gufnz/jaimodules-jai_parser, service/digest.jai:48], [@gmoshkin/dotfiles, jai/pageview.jai:8914], [@fda0/treasure, src/shared/base_hash.jai:19]
MeowBegin :: (Seed: [128] u8, h0: reg, h1: reg, h2: reg, h3: reg, h4: reg, h5: reg, h6: reg, h7: reg) #expand {
    seed := Seed.data;

    #asm {
        movdqu.x h0, [seed];
        movdqu.x h1, [seed + 16];
        movdqu.x h2, [seed + 32];
        movdqu.x h3, [seed + 48];
        movdqu.x h4, [seed + 64];
        movdqu.x h5, [seed + 80];
        movdqu.x h6, [seed + 96];
        movdqu.x h7, [seed + 112];
    }
}

// Mixes `Count` whole 256-byte blocks starting at `Source` into the state registers.
MeowAbsorbBlocks :: (Count: u64, Source: *void, h0: reg, h1: reg, h2: reg, h3: reg, h4: reg, h5: reg, h6: reg, h7: reg) #expand {
    block := cast(*u8) Source;
    remaining := Count;
    prefetch_ahead := Count > MEOW_PREFETCH_LIMIT;

    while remaining > 0 {
        remaining -= 1;

        if prefetch_ahead {
            ahead := block + MEOW_PREFETCH;
            ahead1 := ahead + 0x40;
            ahead2 := ahead + 0x80;
            ahead3 := ahead + 0xc0;

            #if CPU == .X64 {
                #asm {
                    prefetcht0 [ahead];
                    prefetcht0 [ahead1];
                    prefetcht0 [ahead2];
                    prefetcht0 [ahead3];
                }
            }
        }

        MEOW_MIX(h0, h4, h6, h1, h2, block, 0x00);
        MEOW_MIX(h1, h5, h7, h2, h3, block, 0x20);
        MEOW_MIX(h2, h6, h0, h3, h4, block, 0x40);
        MEOW_MIX(h3, h7, h1, h4, h5, block, 0x60);
        MEOW_MIX(h4, h0, h2, h5, h6, block, 0x80);
        MEOW_MIX(h5, h1, h3, h6, h7, block, 0xa0);
        MEOW_MIX(h6, h2, h4, h7, h0, block, 0xc0);
        MEOW_MIX(h7, h3, h5, h0, h1, block, 0xe0);

        block += 0x100;
    }
}

#scope_file
B :: #import "Basic";
