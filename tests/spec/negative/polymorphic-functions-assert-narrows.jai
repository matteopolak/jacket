// An `#assert` on T narrows a polymorphic procedure: a type outside the set is an error.
#import "Basic";

numeric_only :: (v: $T) -> T {
    #assert T == int || T == float;
    return v;
}

main :: () {
    numeric_only("s");
}

// test.mode: "check-fail"
// test.diagnostic_contains: "#assert failed"
