// test: only(.ANDROID)
// Type-checks the whole module through `jacket test --check-only --os android`; running it needs a device. The host
// still compiles this file to find the tests, so everything is under the Android check.
#import "Basic";

#if OS == .ANDROID {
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
} else {
    main :: () {}
}
