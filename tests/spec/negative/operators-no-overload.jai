// An operator on a struct with no overload for it is an error.
#import "Basic";

V :: struct {
    x: int;
}

main :: () {
    a, b := V.{ 1 }, V.{ 2 };
    c := a * b;
}
