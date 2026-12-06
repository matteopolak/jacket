// A procedure type used as a result needs parentheses before the body.
#import "Basic";

f :: (a: int) -> int {
    return a;
}

make :: () -> (int, int) -> int {
    return f;
}

main :: () {}
