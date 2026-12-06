// A struct that instantiates itself with ever new arguments is detected.
#import "Basic";

Rec :: struct(N: int) {
    inner: Rec(N + 1);
}

main :: () {
    r: Rec(1);
}
