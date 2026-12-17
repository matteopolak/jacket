Size :: #type,isa s32 #from(u64);

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "error[distinct-from]: `#from` takes integers of the size of `s32`, and `u64` is not one"
// test.positive_baseline: "distinct-from-same-bits"
// Ours: the `#from` check and its `distinct-from` diagnostic in jaic
