// A parenthesized list as a declaration type is a procedure type: `f: (*T);`.
#import "Basic";

Collector :: struct($T: Type) {
    destroy: (*T);
}

total := 0;

add :: (x: *int) {
    total += x.*;
}

main :: () {
    c: Collector(int);
    c.destroy = add;
    n := 5;

    c.destroy(*n);

    g: (int) -> int = (x: int) -> int {
        return x * 2;
    };

    if total != 5 || g(4) != 8 exit(1);

    print("ok\n");
}

// test.unsupported_modes: ["wasm-interp", "wasm-native"]
// test.required_capabilities: ["native Basic.exit assertion/termination path"]
// Cites: [@jblow-2014-11-22-working-dependency-stuff, 0:01:42], [@jblow-stream-2023-07-21-quality-craftsmanship, 1:42:06]
