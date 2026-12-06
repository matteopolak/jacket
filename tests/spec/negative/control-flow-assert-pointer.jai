// `assert` takes a bool; a pointer is not accepted.
#import "Basic";

Entity :: struct {
    id: int;
}

main :: () {
    entity := New(Entity);
    assert(entity);
}
