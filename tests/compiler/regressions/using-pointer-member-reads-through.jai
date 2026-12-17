// `using a.ptr;` names what `a.ptr` points at when each name is used: changing `a.ptr`
// afterwards moves the names with it, as `a.ptr.x` would.
#import "Basic";

Vec :: struct {
    x: int;
}

Holder :: struct {
    ptr: *Vec;
}

main :: () {
    first := Vec.{ 1 };
    second := Vec.{ 2 };
    a: Holder;
    a.ptr = *first;

    using a.ptr;
    assert(x == 1);

    a.ptr = *second;
    assert(x == 2);

    x = 7;
    assert(first.x == 1 && second.x == 7);
    print("ok\n");
}
// Cites: [@jblow-stream-2025-03-29-buying-melania-coin, 1:15:35], [@jblow-stream-2025-03-26-you-are-educated-stupid-cannot-understand, 1:30:21]
