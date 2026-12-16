Size :: #type s32 #from(u32);

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "error[distinct-from]: `#from` needs a distinct type"
// test.positive_baseline: "distinct-from-same-bits"
