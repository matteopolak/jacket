// A constant that is not a procedure cannot join an overload list.
#import "Basic";

f :: (a: int) -> int {
    return 1;
}

f :: 5;

main :: () {}
