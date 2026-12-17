// New takes `initialize`, like NewArray; `initialized` still works.
#import "Basic";

Defaulted :: struct {
    a: u8 = 7;
    b: s64 = -3;
}

main :: () {
    set := New(Defaulted);

    assert(set.a == 7 && set.b == -3);

    // Skipping the initializer leaves the allocator's bytes, so only the call itself is checked here.
    raw := New(Defaulted, initialize = false);
    raw.* = .{};
    assert(raw.a == 7);

    old := New(Defaulted, initialized = false);
    old.a = 1;

    positional := New(Defaulted, false);
    positional.b = 2;

    print("ok\n");
}
// Cites: [@jblow-2014-10-31-demo-base-language-compile-time-execution, 0:21:33]
