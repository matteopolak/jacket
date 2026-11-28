// Reviewed APK iteration explicitly rejects POINTER; compile rejection required.
A :: #import "Android/Toolchain";

using A;

main :: () {
    apk: A.Android_Apk;
    for *apk {}
}
