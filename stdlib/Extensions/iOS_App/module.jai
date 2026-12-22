// What an iPhone or iPad app written in Jai needs from UIKit: the program's entry point, a window with a Metal layer in
// it, and the unified log.
//
// The program gives the module the app's procedure (`MAIN`). The module defines the program's `main`, which hands the
// main thread to UIKit (`UIApplicationMain`); UIKit makes a window and calls the module back, and the module runs `MAIN`
// on its own thread so the app never blocks the main thread's run loop. When `MAIN` returns the app exits. Import the
// module without a name, so its `main` is the program's:
//
// ```jai,no_run,only(ios)
// #import "Basic";
// #import "Extensions/iOS_App"(MAIN = app_main);
//
// // An example needs a `main` of its own to build; an app that imports the module as above gets the module's.
// main :: () {}
//
// app_main :: () {
//     log_write(.INFO, "game", "the app is up");
//
//     layer := metal_layer();
//     if !layer return;
//
//     log_write(.INFO, "game", tprint("the layer is % pixels wide", drawable_size().width));
// }
// ```
//
// `print` and `log` still write to standard output and error, which `simctl launch --console` shows, and also to the
// unified log (the subsystem `jai`, the category `stdout` or `stderr`), which `log stream` shows.
//
// This code builds only for iOS: `jacket build --target ios-simulator` makes the app, and `jacket check --target ios`
// type-checks it. The UIKit classes it uses are reached through the Objective-C runtime, so the module declares none of
// UIKit; `Metal` has the layer's and the device's methods.

#module_parameters(
    // The procedure to run as the app's main. The module defines the program's `main` and calls it once the app has a
    // window.
    MAIN: () -> () = null
);

#assert OS == .IOS, "Extensions/iOS_App builds only for iOS";
#assert MAIN != null, "give the app's procedure: #import \"Extensions/iOS_App\"(MAIN = app_main);";

#import "Basic";
#import "POSIX";

// `UIApplicationMain`, generated from the iPhoneOS SDK.
#load "symbols.jai";
#load "objc.jai";
#load "entry.jai";
#load "window.jai";
#load "log.jai";
