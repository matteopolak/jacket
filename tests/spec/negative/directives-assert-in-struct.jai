#import "Basic";

Narrow :: struct {
    #assert size_of(s64) <= 4;
    value: s64;
}

main :: () {
    n: Narrow;
}
