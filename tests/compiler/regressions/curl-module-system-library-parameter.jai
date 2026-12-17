// `Curl` takes `LINUX_USE_SYSTEM_LIBRARY` as a module parameter. The module links the system libcurl on every
// platform, so either value is accepted and the bindings are the same.
#import "Basic";
#import "Curl"()(LINUX_USE_SYSTEM_LIBRARY = true);

main :: () {
    print("% %\n", cast(s64) CURLcode.OK, cast(s64) CURLcode.UNSUPPORTED_PROTOCOL);
    assert(CURLcode.OK == 0);
}

// test.unsupported_modes: ["wasm-interp", "wasm-native"]
// test.required_capabilities: ["the system libcurl, which has no wasm build"]
// Ours: the Curl bindings' module parameter
