// context.stack_trace is maintained during #run too.
#import "Basic";

depth_here :: () -> int {
    node := context.stack_trace;
    count := 0;

    while node {
        count += 1;
        node = node.next;
    }

    return count;
}

outer :: () -> int {
    return inner();
}

inner :: () -> int {
    return depth_here();
}

DEPTH :: #run outer();

main :: () {
    if DEPTH < 3 {
        print("FAIL: depth %\n", DEPTH);
        exit(1);
    }

    print("ok\n");
}

// test.unsupported_modes: ["wasm-interp", "wasm-native"]
// test.required_capabilities: ["native Basic.exit assertion/termination path"]
// Cites: [@jblow-stream-2020-07-23-compiler-lets-documenting, 0:24:50], [@nuno-afonso-2020-01-29-joy-programming-jai-part-10-contexts, 0:00:32]
