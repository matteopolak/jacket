#import "Basic";

// `defer,scope(...)` takes a Scope: a variable is not one.
main :: () {
    count := 1;
    defer,scope(count) print("done\n");
}

// test.mode: "check-fail"
// test.diagnostic_contains: "this needs a `Scope`, but this is s64"
