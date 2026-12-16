#import "Basic";

one_two :: () -> int, bool {
    return 1, true;
}

f :: (a: int, b: bool) -> int {
    return a;
}

main :: () {
    f(one_two());
}

// test.mode: "check-fail"
// test.diagnostic_contains: "in call to `f`: missing argument for parameter `b`"
