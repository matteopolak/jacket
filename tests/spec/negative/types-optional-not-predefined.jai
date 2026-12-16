#import "Basic";

Person :: struct {
    age: int;
}

main :: () {
    p: Person;
    age := optional(p.age);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "unknown identifier `optional`"
