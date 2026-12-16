// A format string with more `%` than arguments is reported when compiling; the call never runs.
#import "Basic";

main :: () {
    never := false;

    if never print("% %\n", 1);
}

// test.warning_contains: "the format string requires 2 arguments, but 1 argument is given"
