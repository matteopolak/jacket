// A procedure does not fit a procedure type with another number of arguments.
#import "Basic";

f :: (a: int) -> int {
    return 1;
}

main :: () {
    p: (int, int) -> int = f;
}
