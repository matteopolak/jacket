// The carry-less multiply and the AES round give the same results from the processor's
// instruction and from ordinary code, which is what runs at compile time.
//
// Ours: the building blocks of jaic's standard library
#import "Basic";
SIMD :: #import "Extensions/SIMD";

COUNT :: 64;

// Spreads a counter over all 64 bits.
word :: (n: u64) -> u64 {
    x := (n + 1) * 0x2545_F491_4F6C_DD1D;
    x ^= x >> 29;
    x *= 0x2545_F491_4F6C_DD1D;

    return x ^ (x >> 32);
}

block :: (n: u64) -> SIMD.u8x16 {
    out: SIMD.u8x16;

    for 0..15 out.lanes[it] = cast,trunc(u8) (word(n * 16 + cast(u64) it) >> 24);

    return out;
}

Results :: struct {
    products: [COUNT] SIMD.u64x2;
    rounds: [COUNT] SIMD.u8x16;
}

results :: () -> Results {
    out: Results;

    for 0..COUNT - 1 {
        n := cast(u64) it;

        out.products[it] = SIMD.carryless_multiply(word(n), word(n + 1000));
        out.rounds[it] = SIMD.aes_decrypt_round(block(n), block(n + 1000));
    }

    // The ends of the ranges, where a shift by a whole word would go wrong.
    out.products[0] = SIMD.carryless_multiply(0xFFFF_FFFF_FFFF_FFFF, 0xFFFF_FFFF_FFFF_FFFF);
    out.products[1] = SIMD.carryless_multiply(0xFFFF_FFFF_FFFF_FFFF, 1);

    return out;
}

ORDINARY :: #run results();

main :: () {
    now := results();
    expected := ORDINARY;

    // Every other bit of the 127-bit square of all ones.
    assert(expected.products[0][0] == 0x5555_5555_5555_5555 && expected.products[0][1] == 0x5555_5555_5555_5555);
    assert(expected.products[1][0] == 0xFFFF_FFFF_FFFF_FFFF && expected.products[1][1] == 0);

    for 0..COUNT - 1 {
        for lane: 0..1 assert(now.products[it][lane] == expected.products[it][lane], "product %", it);
        for lane: 0..15 assert(now.rounds[it][lane] == expected.rounds[it][lane], "round %", it);
    }

    print("ok\n");
}

//= stdout
//| ok
