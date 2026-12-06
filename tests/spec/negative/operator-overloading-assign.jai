// The assignment operator `=` cannot be overloaded.
#import "Basic";

V :: struct {
    x: int;
}

operator = :: (a: *V, b: V) {
    a.x = 100;
}

main :: () {
    a: V;
    a = V.{ 5 };
}
