// A call that leaves out a required argument is an error.
#import "Basic";

add :: (a: int, b: int) -> int {
    return a + b;
}

main :: () {
    print("%\n", add(1));
}
