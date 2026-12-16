// What an Android app written as one native activity needs from the system: waiting for its window, reading the files
// it shipped as assets, and writing to the system log. It is built on `Android`, the bindings to the NDK.
//
// The program gives `Android` the app's procedure (`DEFINE_ANDROID_MAIN_AND_CALL_THIS`), which runs on its own thread
// once the activity is in the foreground and finishes the activity when it returns. This module reads what that
// thread's activity keeps: import it next to `Android`, in the program that makes the app.
//
// ```jai,no_run,only(android)
// #import "Basic";
// Android :: #import "Android"()(DEFINE_ANDROID_MAIN_AND_CALL_THIS = app_main);
// App :: #import "Extensions/Android_App";
//
// // The program needs a `main` to be built as an example; the app starts in `app_main`.
// main :: () {}
//
// app_main :: () {
//     App.log_write(.INFO, "game", "waiting for the window");
//     window := App.wait_for_window();
//     if !window return;
//
//     size := Android.ANativeWindow_getWidth(window);
//     App.log_write(.INFO, "game", tprint("the window is % wide", size));
//
//     level, ok := App.read_asset("level.txt");
//     if ok App.log_write(.INFO, "game", cast(string) level);
// }
// ```
//
// This code builds only for Android: `jacket build --target android` makes the app, and
// `jacket check --target android` type-checks it.

#assert OS == .ANDROID, "Extensions/Android_App builds only for Android";

#import "Basic";
#import "POSIX";
Android :: #import "Android";

#assert #exists(Android.android_app_state), "give Android the app's procedure: #import \"Android\"()(DEFINE_ANDROID_MAIN_AND_CALL_THIS = app_main);";

#load "window.jai";
#load "assets.jai";
#load "log.jai";
