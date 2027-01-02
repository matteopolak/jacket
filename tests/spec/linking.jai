// Spec conformance: docs/spec/modules/build-system.md
#import "Basic";

libc :: #system_library "libc";

strlen :: (s: *u8) -> u64 #foreign libc;
abs :: (x: s32) -> s32 #foreign libc;

// Compile-time library use: the compiler loads the library, calls one of its functions, and
// the returned value initializes a constant.
HELLO_LENGTH :: #run strlen("hello, world".data);
ABSOLUTE :: #run abs(-1234);

main :: () {
    assert(HELLO_LENGTH == 12);
    assert(ABSOLUTE == 1234);

    // The same library is linked into the program and called at run time.
    assert(strlen("hello, world".data) == HELLO_LENGTH);
    assert(abs(-1234) == ABSOLUTE);
}

// test.unsupported_modes: ["wasm-interp", "wasm-native"]
// test.required_capabilities: ["host libc for compile-time foreign calls"]
