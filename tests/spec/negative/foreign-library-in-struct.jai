#import "Basic";

Holder :: struct {
    libc :: #system_library "libc";
    value: int;
}

main :: () {
    h: Holder;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "a library is declared at the top level of a file, not inside a struct"
