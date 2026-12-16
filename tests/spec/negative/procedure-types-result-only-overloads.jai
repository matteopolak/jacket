// Two overloads that differ only by their result type are an error.
#import "Basic";

f :: (a: int) -> int {
    return 1;
}

f :: (a: int) -> float {
    return 2;
}

main :: () {
    x: float = f(1);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "identical parameter types"
