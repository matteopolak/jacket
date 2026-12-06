// A type declared in a macro cannot be used outside that macro.
#import "Basic";

makes_type :: () #expand {
    Local :: struct {
        a: int;
    }
}

main :: () {
    makes_type();
    x: Local;
}
