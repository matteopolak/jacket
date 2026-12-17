Size :: #type,distinct s32 #from(u32);

main :: () {
    n: Size = 1;
    m: u32 = n;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "type mismatch: expected `u32`, found `Size`"
// test.positive_baseline: "distinct-from-same-bits"
// Ours: the `#from` check and its `distinct-from` diagnostic in jaic
