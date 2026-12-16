// With Math and POSIX both imported, a float32 variable picks Math's float32 floor.
#import "Basic";
#import "Math";
#import "POSIX"; // jailint: allow(unused_import)

#assert OS_IS_UNIX;

main :: () {
    v := 1.0;
    r := floor(12 * v);

    assert(type_of(r) == float32);
    assert(r == 12.0);

    print("ok\n");
}

// test.unsupported_modes: ["wasm-interp", "wasm-native"]
// test.required_capabilities: ["POSIX imports"]
// test.required_os: ["linux", "macos"]
