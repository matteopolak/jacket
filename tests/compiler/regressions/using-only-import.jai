// Cites: [@jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks, 1:53:27], [@jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks, 2:05:05]
// Reviewed module filters expose only selected short names. The named module
// remains available for explicit qualified access to its other public exports.
using,only(print, String_Builder) B :: #import "Basic";
using,only(join) S :: #import "String";

#assert !#exists(contains);

assert :: (ok: bool) {
    if !ok exit(1);
} // Basic's assert is not the one picked

exit :: (code: s32) #foreign libc;
libc :: #system_library "libc";

main :: () {
    assert(join("a", "b") == "ab"); // jailint: allow(leaked_temporary) only the listed names are in scope, not `temp`
    assert(S.contains("hello", "ell"));
    builder: String_Builder; // jailint: allow(unused_variable) names a listed type
    print("ok\n");
}

// test.unsupported_modes: ["wasm-interp", "wasm-native"]
// test.required_capabilities: ["native Basic.exit assertion/termination path"]
