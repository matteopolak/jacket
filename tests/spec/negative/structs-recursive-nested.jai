#import "Basic";

Tree :: struct {
    branch: struct {
        inner: Tree;
    };
}

main :: () {
    t: Tree;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "struct `Tree` contains itself"
