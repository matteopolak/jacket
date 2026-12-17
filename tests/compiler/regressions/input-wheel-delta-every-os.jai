// `Input.WHEEL_DELTA` is the size of one wheel notch on every host, not only on Linux (jaiui divides
// `mouse_delta_z` by it).
#import "Basic";
Input :: #import "Input";

main :: () {
    notches := Input.mouse_delta_z / Input.WHEEL_DELTA;
    assert(Input.WHEEL_DELTA == 120);
    assert(notches == 0);
    print("ok\n");
}

// test.unsupported_modes: ["wasm-interp", "wasm-native"]
// test.required_capabilities: ["a native window handle type (Window_Type has no wasm target)"]
// Cites: [@52gearsent-svg/focus, modules/Linux_Display/ldx_input.jai:359]
