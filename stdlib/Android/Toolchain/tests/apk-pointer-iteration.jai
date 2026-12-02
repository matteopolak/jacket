// test: skip_on(.WASM, reason = "needs the System module, which has no wasm target") compile_fail("APK iteration yields values, not pointers")
// Iterating an `Android_Apk` by pointer is rejected: its entries are values made while iterating.
A :: #import "Android/Toolchain";

using A;

main :: () {
    apk: A.Android_Apk;
    for *apk {}
}
