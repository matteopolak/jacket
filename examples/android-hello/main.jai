// The smallest Android app: it logs a line and ends. Build it with
// `jacket build --target android`, install `target/out/android/debug/hello.apk`, and read the
// line with `adb logcat -s jai`.
#import "Basic";
Android :: #import "Android"()(DEFINE_ANDROID_MAIN_AND_CALL_THIS = app_main);

app_main :: () {
    Android.__android_log_write(cast(s32) Android.android_LogPriority.INFO, "jai", "JAI_ANDROID_HELLO: hello from Jai");
    print("JAI_ANDROID_HELLO: and through print\n");
}
