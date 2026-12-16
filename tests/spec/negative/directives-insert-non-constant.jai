#import "Basic";

main :: () {
    text := "x := 1;";
    #insert text;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "cannot use local `text` in a compile-time expression: its value is only known at runtime"
