// A value that holds itself prints as deep as `print` follows it, in code the compiler runs on a
// fiber too, whose stack is smaller than a thread's.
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

STACK_BYTES :: 1024 * 1024;

Kids :: struct {
    kids: [] Kids;
}

outside: Fiber_Context;
inside: Fiber_Context;
printed: s64;

print_kids :: (data: *void) #c_call {
    new_context: #Context;
    push_context new_context {
        kids: [1] Kids;
        kids[0].kids = kids;
        text := sprint("%", kids[0]);

        printed = text.count;
        free(text);
    }

    while true fiber_switch(*inside, *outside);
}

count_printed :: () -> s64 {
    stack := alloc(STACK_BYTES);

    fiber_init(*inside, stack, STACK_BYTES, print_kids, null);
    fiber_switch(*outside, *inside);
    fiber_free(*inside);
    free(stack);

    return printed;
}

PRINTED :: #run count_printed();

main :: () {
    #assert PRINTED > 0;
    print("ok\n");
}
// test.required_capabilities: ["compile-time fibers, which the wasm builds of the compiler lack"]
// test.unsupported_modes: ["wasm-interp", "wasm-native"]
// Ours: how much stack an interpreted call takes
