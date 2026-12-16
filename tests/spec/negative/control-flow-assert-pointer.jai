// `assert` takes a bool; a pointer is not accepted.
#import "Basic";

Entity :: struct {
    id: int;
}

main :: () {
    entity := New(Entity);
    assert(entity);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "in call to `assert`: argument of type `*Entity` does not match parameter type `bool`"
