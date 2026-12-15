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
