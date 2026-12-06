// A string literal is the C string of its bytes where a `*u8` is declared.
#import "Basic";

FILTER: *u8 : "DIRS*;.png;.c";

main :: () {
    assert(to_string(FILTER) == "DIRS*;.png;.c");

    print("ok\n");
}
