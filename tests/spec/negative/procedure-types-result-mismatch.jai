// A procedure does not fit a procedure type with another result type.
#import "Basic";

f :: (a: int) -> int {
    return 1;
}

main :: () {
    p: (int) -> float = f;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "no overload matches the procedure type"
