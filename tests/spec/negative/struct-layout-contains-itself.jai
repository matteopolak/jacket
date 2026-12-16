// A struct cannot be sized until all its member types are known, so it cannot hold itself by value.
#import "Basic";

Node :: struct {
    inner: Node;
    value: int;
}

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "struct `Node` contains itself (use a pointer)"
