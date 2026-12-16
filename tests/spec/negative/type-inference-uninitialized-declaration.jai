#import "Basic";

main :: () {
    x := ---;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "declaration needs a type or a value"
