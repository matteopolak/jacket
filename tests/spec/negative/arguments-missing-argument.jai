// A call that leaves out a required argument is an error.
#import "Basic";

add :: (a: int, b: int) -> int {
    return a + b;
}

main :: () {
    print("%\n", add(1));
}

// test.mode: "check-fail"
// test.diagnostic_contains: "in call to `add`: missing argument for parameter `b`"
