// An argument whose enum type comes from its parameter may stand before the values of C varargs, which
// are passed as the types they have.
// Cites: [@ahmedqarmout2/raylib-jai, examples/core/core_storage_values.jai:86]
#import "Basic";

libc :: #system_library "libc";

Size :: enum u64 {
    SHORT :: 8;
    LONG :: 64;
}

snprintf :: (buffer: *u8, size: Size, format: *u8, args: ..*u8) -> s32 #foreign libc;

main :: () {
    saved := true;
    buffer: [64] u8;
    name := to_c_string("score");
    state := to_c_string(ifx saved then "saved" else "lost");
    written := snprintf(buffer.data, ifx saved then .LONG else .SHORT, "%s: %i, %s", name, cast(s32) 42, state);

    assert(written == 16);
    assert(to_string(buffer.data) == "score: 42, saved");
}

// test.unsupported_modes: ["wasm-interp", "wasm-native"]
// test.required_capabilities: ["libc"]
