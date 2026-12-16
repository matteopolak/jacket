#import "Basic";

Filtered :: #import,string "kept :: 5; hidden_one :: 6;";

using,only(kept) Filtered;

main :: () {
    print("%\n", hidden_one);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "unknown identifier `hidden_one`"
