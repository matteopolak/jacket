// The register-level steps behind the Meow hash. Parameters named `r1` to `r6` and `h0` to `h7` are 128-bit vector registers.

// A 128-bit vector register operand.
Lane :: __reg;

// The page size the hash assumes when it decides whether a 16-byte load may cross the end of its input, in bytes.
PAGE_SIZE :: 4096;

// How many bytes ahead of the block being mixed the hash prefetches.
PREFETCH_DISTANCE :: 4096;

// The number of blocks above which the hash prefetches.
PREFETCH_THRESHOLD :: 0x3ff;

// 16 bytes of 255 followed by 16 zeros; a load at `16 - count` keeps the first `count` bytes of a block.
mask_lengths: [32] u8 = u8.[255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

// Counts 0 to 15 twice; a load at the alignment gives the shuffle that moves a block into place.
shift_adjustments: [32] u8 = u8.[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];

// Stops the program with a message on an x64 processor without AES-NI, which the mixing steps run.
// Compile-time execution computes them; a build for another CPU stops here.
require_aes :: () {
    #if CPU == .X64 {
        if #compile_time || aes_found return;

        a: u32 = 1;
        b: u32;
        c: u32;
        d: u32;

        #asm { cpuid a, b, c, d; }
        // AES-NI is `ecx` bit 25 of leaf 1.
        aes_found = (c & (1 << 25)) != 0;

        if !aes_found assert(false, "meow_hash needs a processor with AES-NI");
    } else {
        #assert CPU == .X64 "meow_hash needs an x64 CPU: its hash is held in x86 registers and computed with AES instructions.";
    }
}

// One mixing step on registers: `i1` to `i4` hold the input vectors.
mix_lanes :: (r1: Lane, r2: Lane, r3: Lane, r4: Lane, r5: Lane, i1: Lane, i2: Lane, i3: Lane, i4: Lane) #expand {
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
mix_block :: (r1: Lane, r2: Lane, r3: Lane, r4: Lane, r5: Lane, Source: *u8, $Offset: s64) #expand {
    #asm {
        movdqu.x i1:, [Source + Offset + 15];
        movdqu.x i2:, [Source + Offset];
        movdqu.x i3:, [Source + Offset + 1];
        movdqu.x i4:, [Source + Offset + 16];
    }

    mix_lanes(r1, r2, r3, r4, r5, i1, i2, i3, i4);
}

// The finishing round: folds six state registers into one another.
shuffle_lanes :: (r1: Lane, r2: Lane, r3: Lane, r4: Lane, r5: Lane, r6: Lane) #expand {
    #asm {
        aesdec r1, r4;
        paddq r2, r5;
        pxor r4, r6;
        aesdec r4, r2;
        paddq r5, r6;
        pxor r2, r3;
    }
}

// Mixes `Count` whole 256-byte blocks starting at `Source` into the state registers.
absorb_blocks :: (Count: u64, Source: *void, h0: Lane, h1: Lane, h2: Lane, h3: Lane, h4: Lane, h5: Lane, h6: Lane, h7: Lane) #expand {
    block := cast(*u8) Source;
    remaining := Count;
    prefetch_ahead := Count > PREFETCH_THRESHOLD;

    require_aes();

    while remaining > 0 {
        remaining -= 1;

        if prefetch_ahead {
            #if CPU == .X64 {
                #asm {
                    prefetcht0 [block + PREFETCH_DISTANCE];
                    prefetcht0 [block + PREFETCH_DISTANCE + 0x40];
                    prefetcht0 [block + PREFETCH_DISTANCE + 0x80];
                    prefetcht0 [block + PREFETCH_DISTANCE + 0xc0];
                }
            }
        }

        mix_block(h0, h4, h6, h1, h2, block, 0x00);
        mix_block(h1, h5, h7, h2, h3, block, 0x20);
        mix_block(h2, h6, h0, h3, h4, block, 0x40);
        mix_block(h3, h7, h1, h4, h5, block, 0x60);
        mix_block(h4, h0, h2, h5, h6, block, 0x80);
        mix_block(h5, h1, h3, h6, h7, block, 0xa0);
        mix_block(h6, h2, h4, h7, h0, block, 0xc0);
        mix_block(h7, h3, h5, h0, h1, block, 0xe0);

        block += 0x100;
    }
}

#scope_file

#import "Basic";

aes_found := false;
