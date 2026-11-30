// A global variable of a struct type names the struct's constant members, including types,
// in a type position: `Sys.Window` with `Sys: Lib;`. Only the variable's type is needed.
#import "Basic";

Lib :: struct {
    Window :: u64;
    Count :: 3;
    Handles :: struct {
        id: Window;
    }
}

Sys: Lib;

Holder :: struct {
    handle: Sys.Window;
    pair: [Sys.Count] Sys.Window;
    inner: Sys.Handles;
}

main :: () {
    h: Holder;
    h.handle = 7;
    h.pair[2] = 9;
    h.inner.id = 5;
    assert(h.handle + h.pair[2] + h.inner.id == 21);
    assert(size_of(Sys.Window) == 8);
    assert(Sys.Count == 3);
}
