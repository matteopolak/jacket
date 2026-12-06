#import "Basic";

Holder :: struct {
    libc :: #system_library "libc";
    value: int;
}

main :: () {
    h: Holder;
}
