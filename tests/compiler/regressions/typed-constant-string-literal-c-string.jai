// A string literal is the C string of its bytes where a `*u8` is declared.
#import "Basic";

FILTER: *u8 : "DIRS*;.png;.c";

main :: () {
    assert(to_string(FILTER) == "DIRS*;.png;.c");

    print("ok\n");
}
// Cites: [@valigo-2025-11-05-systems-programming-linux-jai-test-runner, 1:56:06], [@jblow-stream-2019-01-29-animation-enhancements-variables-turning-change, 2:06:55]
