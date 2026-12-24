// `cpuid` writes `rbx`, which no variable of a block is given: the block puts it back, so values
// the compiler keeps there, its own and its caller's, are unchanged afterwards.
// Ours: the planner's own rule that no variable is given `rbx`.
#import "Basic";

query :: () -> u32 {
    b: u32;

    #if CPU == .X64 {
        a: u32 = 1;
        c, d: u32;
        #asm { cpuid a, b, c, d; }
    }

    return b;
}

// Enough values live across the calls and the block to fill the registers a call preserves.
sum :: (seed: u64) -> u64 {
    v0 := seed + 1;
    v1 := seed * 3;
    v2 := seed ^ 5;
    v3 := seed + 7;
    v4 := seed * 11;
    v5 := seed ^ 13;
    v6 := seed + 17;
    v7 := seed * 19;
    ignored := query();

    #if CPU == .X64 {
        a: u32 = 0;
        b, c, d: u32;
        #asm { cpuid a, b, c, d; }
    }

    ignored += query();

    return v0 + v1 * 2 + v2 * 4 + v3 * 8 + v4 * 16 + v5 * 32 + v6 * 64 + v7 * 128;
}

main :: () {
    total: u64;
    expected: u64;

    for seed: 1..100 {
        s := cast(u64) seed;
        total += sum(s);
        expected += (s + 1) + s * 3 * 2 + (s ^ 5) * 4 + (s + 7) * 8 + s * 11 * 16 + (s ^ 13) * 32 + (s + 17) * 64 + s * 19 * 128;
    }

    print("%\n", ifx total == expected then "ok" else "rbx was lost");
}
