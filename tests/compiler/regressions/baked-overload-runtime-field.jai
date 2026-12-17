// A runtime field read cannot bind a baked parameter: `Push(*arr, xx p.t)` picks the `elem` overload.
#import "Basic";

S :: struct {
    t: *Type_Info;
}

Push :: (arr: *[..] $T, $initialize := true) -> *T {
    exit(1);
    return null;
}

Push :: (arr: *[..] $T, elem: T) -> *T {
    array_add(arr, elem);
    return null;
}

main :: () {
    s := S.{ type_info(int) };
    p := *s;
    arr: [..] *Type_Info_Struct;
    Push(*arr, xx p.t);
}

// test.unsupported_modes: ["wasm-interp", "wasm-native"]
// test.required_capabilities: ["native Basic.exit assertion/termination path"]
// Cites: [@jblow-stream-2019-09-04-compiler-pro-gramming-o2cilbogtxs, 3:18:50], [@jblow-stream-2019-01-29-compiler-debugging-simplification-involving, 0:24:22]
