#import "Basic";

A :: struct {
    id: int;
}

B :: struct {
    id: int;
}

main :: () {
    a: A;
    b: B;
    using a;
    using b;
    id = 1;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`id` is ambiguous: more than one `using` variable has a member of that name"
