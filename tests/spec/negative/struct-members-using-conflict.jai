#import "Basic";

A :: struct {
    id: int;
}

B :: struct {
    id: int;
}

Both :: struct {
    using a: A;
    using b: B;
}

main :: () {
    d: Both;
    d.id = 1;
}
