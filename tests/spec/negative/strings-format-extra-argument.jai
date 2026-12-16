// A format string with fewer `%` than arguments is reported when compiling.
#import "Basic";

main :: () {
    print("%\n", 1, 2);
}

// test.warning_contains: "the format string requires 1 argument, but 2 arguments are given"
