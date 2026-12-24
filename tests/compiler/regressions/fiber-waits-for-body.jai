// Code on a fiber that `#run` switched to can reach what the compiler has not built yet: the
// fiber's entry procedure, a procedure only it calls, one called from a second fiber while the
// first waits to be switched back to, and a `#dynamic_specialize`. Each time the fiber waits for
// the compiler and goes on where it was.
#import "Basic";

Fiber_Context :: struct {
    sp: *void;
    stack_low: *void;
    stack_high: *void;
    stack_dealloc: *void;
}

fiber_init :: (fiber: *Fiber_Context, stack: *void, size: s64, entry: (data: *void) #c_call, data: *void) #intrinsic;
fiber_switch :: (from: *Fiber_Context, to: *Fiber_Context) #intrinsic;
fiber_free :: (fiber: *Fiber_Context) #intrinsic;

STACK_BYTES :: 64 * 1024;

contexts: [3] Fiber_Context;
total: s64;

Sized :: struct($count: s64) {
    items: [count] u8;
}

sized_of :: (count: s64) -> Type #compile_time {
    return #dynamic_specialize Sized(count = count);
}

// Nothing but the fibers calls these, so none is built before a fiber gets there.
seven :: () -> s64 {
    return 7;
}

eleven :: () -> s64 {
    return 11;
}

thirteen :: () -> s64 {
    return 13;
}

first :: (data: *void) #c_call {
    new_context: #Context;
    push_context new_context {
        total += seven();
        fiber_switch(*contexts[1], *contexts[2]);
        total += eleven();
    }

    while true fiber_switch(*contexts[1], *contexts[0]);
}

second :: (data: *void) #c_call {
    new_context: #Context;
    push_context new_context {
        total += thirteen();
        made := cast(*Type_Info_Struct) sized_of(17);
        total += made.runtime_size;
    }

    while true fiber_switch(*contexts[2], *contexts[1]);
}

run_fibers :: () -> s64 {
    stacks: [3] *void;

    for 1..2 stacks[it] = alloc(STACK_BYTES);

    fiber_init(*contexts[1], stacks[1], STACK_BYTES, first, null);
    fiber_init(*contexts[2], stacks[2], STACK_BYTES, second, null);
    fiber_switch(*contexts[0], *contexts[1]);

    for 1..2 {
        fiber_free(*contexts[it]);
        free(stacks[it]);
    }

    return total;
}

TOTAL :: #run run_fibers();

main :: () {
    #assert TOTAL == 7 + 11 + 13 + 17;
    print("ok\n");
}
// test.required_capabilities: ["compile-time fibers, which the wasm builds of the compiler lack"]
// test.unsupported_modes: ["wasm-interp", "wasm-native"]
// Ours: waiting for the compiler on a compile-time fiber
