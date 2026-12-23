// What an Android app written as one native activity needs from the system: the entry point the system calls, waiting
// for the app's window, reading the files it shipped as assets, and writing to the system log. It is built on `Android`,
// the bindings to the NDK.
//
// The program gives the module the app's procedure (`MAIN`), which runs on its own thread once the activity is in the
// foreground and finishes the activity when it returns. The module's state is private; read it through the
// procedures below.
//
// ```jai,no_run,only(android)
// #import "Basic";
// Android :: #import "Android";
// App :: #import "Extensions/Android_App"(MAIN = app_main);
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

#module_parameters(
    // The procedure to run as the app's main. The module defines the Android entry points and calls it.
    MAIN: () -> () = null,
    // Waits until the app is in the foreground before calling `MAIN`.
    WAIT_FOR_FOREGROUND := true
);

#assert OS == .ANDROID, "Extensions/Android_App builds only for Android";
#assert MAIN != null, "give the app's procedure: #import \"Extensions/Android_App\"(MAIN = app_main);";

#import "Basic";
#import "POSIX";
Android :: #import "Android";
App_Files :: #import "internal/app-files";

#load "entry.jai";
#load "window.jai";
#load "assets.jai";
#load "log.jai";
