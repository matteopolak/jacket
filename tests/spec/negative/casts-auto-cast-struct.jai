// An auto cast between two unrelated structs is rejected: no conversion is known.
#import "Basic";

A :: struct {
    x: int;
}

B :: struct {
    y: float;
}

main :: () {
    a := A.{ 1 };
    b: B = xx a;
    print("%\n", b.y);
}
