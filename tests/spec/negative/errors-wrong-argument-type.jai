#import "Basic";

add :: (a: int, b: int) -> int {
    return a + b;
}

main :: () {
    print("%\n", add(1, "two"));
}

// test.mode: "check-fail"
// test.diagnostic_contains: "in call to `add`: argument of type `string` does not match parameter type `s64`"
