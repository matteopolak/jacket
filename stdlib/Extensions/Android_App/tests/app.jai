// test: only(.ANDROID) check_only
// Type-checks the whole module for Android: the entry point, the window, the assets and the log. Running it needs a
// device; the hello sample does that on the emulator (`tools/ci/android_emulator_smoke.sh`). `jacket test --os android`
// picks this file up on any machine; without `--os android` it is left out, as the module builds only for Android.
#import "Basic";
Android :: #import "Android";
App :: #import "Extensions/Android_App"(MAIN = app_main);

app_main :: () {
    App.log_write(.INFO, "jai", "starting");

    window := App.wait_for_window();
    if !window return;

    assert(App.current_window() == window);
    assert(Android.ANativeWindow_getWidth(window) > 0);

    bytes, ok := App.read_asset("level.txt");
    if ok {
        defer array_free(bytes);
        App.log_write(.INFO, "jai", tprint("% bytes", bytes.count));
    }
}

// The program needs a `main` to be checked as one; the app starts in `app_main`.
main :: () {}

//= exit 0
