// Under `#add_context` through a pointer, a block that changes the arguments is an error.
#import "Basic";

Ring :: struct(T: Type) #modify {
    T = int;
    return true;
} {
    items: [4] T;
}

Entry :: struct {
    id: int;
}

#add_context ring: *Ring(Entry);

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "changes its arguments"
