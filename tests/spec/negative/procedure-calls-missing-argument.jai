// A call that leaves out a required argument is an error.
#import "Basic";

f :: (a: int, b: int) -> int {
    return a + b;
}

main :: () {
    f(1);
}
