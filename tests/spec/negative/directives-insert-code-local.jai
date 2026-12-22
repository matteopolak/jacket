#import "Basic";

// Code that names a local, inserted where it is evaluated at compile time.
main :: () {
    height := 5;
    doubled :: #code height * 2;
    result :: #insert doubled;
    print("%\n", result);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "cannot use local `height` in a compile-time expression: its value is only known at runtime"
