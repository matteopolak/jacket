// A for_expansion may forward its body to another for_expansion: `it` / `it_index` come from the
// macro that inserts the body.
#import "Basic";

A :: struct {
    x: [3] int;
}

for_expansion :: (a: *A, body: Code, flags: For_Flags) #expand {
    for i: 0..a.x.count - 1 {
        `it := a.x[i];
        `it_index := i;
        #insert body;
    }
}

B :: struct {
    a: A;
}

for_expansion :: (b: *B, body: Code, flags: For_Flags) #expand {
    for_expansion(*b.a, body, flags);
}

main :: () {
    b: B;
    b.a.x = .[1, 2, 3];
    s := 0;
    for b s += it;
    if s != 6 exit(1);

    t := 0;
    for v, i: b t += v * i;
    if t != 8 exit(2);

    print("ok\n");
}

// test.unsupported_modes: ["wasm-interp", "wasm-native"]
// test.required_capabilities: ["native Basic.exit assertion/termination path"]
// Cites: [@jblow-stream-2020-12-03-programming-compiler-bugs-then-maybe-game, 4:12:02], [@jblow-stream-2019-09-04-compiler-pro-gramming, 3:03:14]
