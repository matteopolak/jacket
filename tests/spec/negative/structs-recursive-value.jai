#import "Basic";

Tree :: struct {
    left: Tree;
}

main :: () {
    t: Tree;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "contains itself (use a pointer)"
