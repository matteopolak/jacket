// A traced call made from an inline (untraced) procedure records the line of the inline call
// in the caller's node, not a line of the inline procedure's source.
#import "Basic";

caller_line :: () -> s64 {
    return context.stack_trace.next.line_number;
}

through_inline :: inline () -> s64 {
    x := 1;
    return caller_line() * x;
}

main :: () {
    // The location is taken on the next line, so this holds whatever the layout.
    line := through_inline();
    here := #location();

    if line != here.line_number - 1 {
        print("FAIL: % vs %\n", line, here.line_number - 1);
        exit(1);
    }

    print("ok\n");
}

// test.unsupported_modes: ["wasm-interp", "wasm-native"]
// test.required_capabilities: ["native Basic.exit assertion/termination path"]
// Cites: [@jblow-stream-2020-07-23-compiler-lets-documenting, 0:24:50], [@nuno-afonso-2020-01-29-joy-programming-jai-part-10-contexts, 0:00:32]
