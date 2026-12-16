#import "Basic";

main :: () {
    yes := true;
    n := 1;
    z := yes + n;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`bool` and `s64` cannot be combined"
