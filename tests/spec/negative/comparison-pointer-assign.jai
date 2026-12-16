// A pointer is not dereferenced automatically when it is assigned to a value of the pointee type.
#import "Basic";

main :: () {
    value := 1;
    pointer := *value;
    copy := 5;

    copy = pointer;
    print("%\n", copy);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "type mismatch: expected `s64`, found `*s64`"
