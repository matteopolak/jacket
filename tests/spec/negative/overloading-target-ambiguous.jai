// Two overloads that fit the target type are ambiguous.
#import "Basic";

over :: (a: $T) {}
over :: (a: s64) {}

main :: () {
    v: (s64) -> void = over;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "2 overloads fit procedure type (s64)"
