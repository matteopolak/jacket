// A pointer to a struct with an `#as` member passes as that member's value.
#import "Basic";

Base :: struct {
    x: int;
}

Derived :: struct {
    pad: int;
    #as using base: Base;
}

get_x :: (using b: Base) -> int {
    return x;
}

main :: () {
    d: Derived;
    d.x = 42;
    if get_x(*d) != 42 exit(1);
    if get_x(d) != 42 exit(2);

    print("ok\n");
}

// Auto-dereference: `*Thing` passes and returns as `Thing`.
Thing :: struct {
    v: int;
}

thing_v :: (t: Thing) -> int {
    return t.v;
}

deref_return :: (p: *Thing) -> Thing {
    return p;
}

#run {
    t := Thing.{ 5 };
    assert(thing_v(*t) == 5);
    assert(deref_return(*t).v == 5);
}

// Auto-dereference through a polymorphic restriction: `$B/Box` given `*Box(int)`.
Box :: struct(T: Type) {
    v: T;
}

box_value :: (b: $B/Box) -> B.T {
    return b.v;
}

#run {
    b := Box(int).{ 9 };
    assert(box_value(*b) == 9);
}

// A pointer to a struct passes as the value of its `#as` member, whatever the member's type: a
// handle wrapper (`#as handle: VkDevice`, itself a pointer type) given as `*Wrapper`, and a scalar.
Handle_Payload :: struct {
    x: int;
}

Handle :: *Handle_Payload;

Handle_Wrapper :: struct {
    other: int;
    #as handle: Handle;
}

Id_Wrapper :: struct {
    #as id: u32;
}

handle_x :: (h: Handle) -> int {
    return h.x;
}

id_of :: (id: u32) -> u32 {
    return id;
}

#run {
    payload := Handle_Payload.{ 7 };
    w: Handle_Wrapper;
    w.handle = *payload;
    assert(handle_x(w) == 7);
    assert(handle_x(*w) == 7);

    id := Id_Wrapper.{ 5 };

    assert(id_of(*id) == 5);
}

// A pointer to a struct whose `#as` member is a pointer to a derived type passes as a pointer to
// that type's base: the member's pointer, moved to the base (`*GpuBuffer` where `*Resource` is
// expected, with `#as buffer: *Buffer` and `Buffer` having `#as using Resource`).
Resource :: struct {
    id: int;
}

Buffer :: struct {
    pad: int;
    #as using resource: Resource;
}

Gpu_Buffer :: struct {
    #as buffer: *Buffer;
    count: int;
}

resource_id :: (r: *Resource) -> int {
    return r.id;
}

#run {
    b: Buffer;
    b.id = 11;
    g := Gpu_Buffer.{ *b, 2 };

    assert(resource_id(*g) == 11);
}

// test.unsupported_modes: ["wasm-interp", "wasm-native"]
// test.required_capabilities: ["native Basic.exit assertion/termination path"]
// Cites: [@jblow-stream-2025-03-28-late-night-overhead-map-club, 1:19:38]
