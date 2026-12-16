#import "Basic";

add :: (a: int, b: int) -> int {
    return a + b;
}

main :: () {
    print("%\n", add(1, 2, 3));
}

// test.mode: "check-fail"
// test.diagnostic_contains: "in call to `add`: too many arguments: it takes at most 2"
