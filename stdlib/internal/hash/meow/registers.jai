// The register-level building blocks of Meow hash: one round of mixing, the final shuffle, the block
// loop, and the readers for the 128-bit result. The state lives in the `#asm` vector registers of the
// caller, which pass them in by name.

// Reads constant lane `INDEX` of the result register `hash`: 0 is the low half, 1 the high half.
// ```jai,ignore
// #asm { pxor hash:, hash; }
// MeowHash(MeowDefaultSeed, 0, null, hash);
// high := MeowU64From(hash, 1);
// ```
MeowU64From :: (hash: reg, $INDEX: s32) -> u64 #expand {
    #assert INDEX >= 0 && INDEX < 2;
    result: u64;

    #if INDEX == 0 {
        #asm { movq result, hash; }
    } else {
        #asm { pextrq result, hash, 1; }
    }

    return result;
}

// Reads 32-bit lane `INDEX` (0 to 3) of the result register `hash`. `INDEX` must be a constant.
MeowU32From :: (hash: reg, $INDEX: s32) -> u32 #expand {
    #assert INDEX >= 0 && INDEX < 4;
    result: u32;

    #asm { pextrd result, hash, INDEX; }

    return result;
}

// Prints `label`, then one line per state register with its two 64-bit lanes in decimal.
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

// One mixing step on registers: `i1` to `i4` are the four input vectors.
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

// One mixing step on the 32 bytes at `ptr + OFFSET`, read as four overlapping vectors.
MEOW_MIX :: (r1: reg, r2: reg, r3: reg, r4: reg, r5: reg, ptr: *u8, $OFFSET: s64) #expand {
    {
        p0 := ptr + OFFSET + 15;
        p1 := ptr + OFFSET;
        p2 := ptr + OFFSET + 1;
        p3 := ptr + OFFSET + 16;

        #asm {
            movdqu.x i1:, [p0];
            movdqu.x i2:, [p1];
            movdqu.x i3:, [p2];
            movdqu.x i4:, [p3];
        }

        MEOW_MIX_REG(r1, r2, r3, r4, r5, i1, i2, i3, i4);
    }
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

    while remaining > 0 {
        MEOW_MIX(h0, h4, h6, h1, h2, block, 0x00);
        MEOW_MIX(h1, h5, h7, h2, h3, block, 0x20);
        MEOW_MIX(h2, h6, h0, h3, h4, block, 0x40);
        MEOW_MIX(h3, h7, h1, h4, h5, block, 0x60);
        MEOW_MIX(h4, h0, h2, h5, h6, block, 0x80);
        MEOW_MIX(h5, h1, h3, h6, h7, block, 0xa0);
        MEOW_MIX(h6, h2, h4, h7, h0, block, 0xc0);
        MEOW_MIX(h7, h3, h5, h0, h1, block, 0xe0);

        block += 256;
        remaining -= 1;
    }
}

#scope_file
B :: #import "Basic";
