// The smallest Android app: it logs a line and ends. Build it with
// `jacket build --target android`, install `target/out/android/debug/hello.apk`, and read the
// line with `adb logcat -s jai`.
#import "Basic";
App :: #import "Extensions/Android_App"(MAIN = app_main);

app_main :: () {
    App.log_write(.INFO, "jai", "JAI_ANDROID_HELLO: hello from Jai");
    print("JAI_ANDROID_HELLO: and through print\n");
}
