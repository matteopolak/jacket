#import "Basic";

A :: struct {
    id: int;
}

B :: struct {
    id: int;
}

main :: () {
    a: A;
    b: B;
    using a;
    using b;
    id = 1;
}
