// A procedure body may use a name another body declares into the file through
// `#insert,scope(...)`, whichever is lowered first.
#import "Basic";

Top :: #code();

uses :: () -> int {
    g: Generated;
    g.value = 5;
    return g.value;
}

declares :: () {
    #insert,scope(Top) "Generated :: struct { value: int; }";
}

main :: () {
    declares();
    if uses() != 5 exit(1);
    print("ok\n");
}

// test.unsupported_modes: ["wasm-interp", "wasm-native"]
// test.required_capabilities: ["native Basic.exit assertion/termination path"]
// Cites: [@onelivesleft/jai-cookbook, compiling/generate_code_for_tags.jai:59]
