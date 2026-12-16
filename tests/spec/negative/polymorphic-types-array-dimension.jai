// A polymorphic array dimension needs a fixed-size array.
#import "Basic";

f :: (a: [$N] int) -> int {
    return N;
}

main :: () {
    v: [] int;
    f(v);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "array kind mismatch"
