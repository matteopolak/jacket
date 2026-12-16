// A call that no overload accepts is an error.
#import "Basic";

f :: (a: int) -> int {
    return 1;
}

f :: (a: float) -> int {
    return 2;
}

main :: () {
    f("s");
}

// test.mode: "check-fail"
// test.diagnostic_contains: "no overload of `f` matches these arguments"
