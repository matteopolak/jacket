# Android_App

`Extensions/Android_App` is for an app that is a single native activity, built with `jacket build --target android`. It waits for the window, reads the files shipped as assets and writes to the system log, on top of `Android`, the NDK bindings, and it builds only for Android.

You import it with your app's procedure as `MAIN`. The module defines the entry point the system calls, runs `MAIN` on a thread of its own once the activity is in the foreground (`WAIT_FOR_FOREGROUND = false` doesn't wait), and finishes the activity when it returns.

```jai no_run
#import "Basic";
Android :: #import "Android";
App :: #import "Extensions/Android_App"(MAIN = app_main);

main :: () {}

app_main :: () {
    App.log_write(.INFO, "game", "waiting for the window");

    window := App.wait_for_window();
    if !window return;

    width := Android.ANativeWindow_getWidth(window);
    App.log_write(.INFO, "game", tprint("the window is % wide", width));

    level, found := App.read_asset("level.txt");
    if found App.log_write(.INFO, "game", cast(string) level);
}
```

| Procedure | What it does |
| --- | --- |
| `wait_for_window()` | blocks until there is a window; null when the activity is destroyed first |
| `current_window()` | the window now, or null |
| `read_asset(name)` | the bytes of a file from `android/assets` and whether it was found |
| `log_write(priority, tag, text)` | a line in the system log, read with `adb logcat -s tag` |

The window belongs to the system and can be taken away at any time, for example when the app goes to the background, so ask `current_window` again each frame. A call on a window the system took away fails; the pointer itself stays valid until the app is given another window or the activity ends.

The system destroys the activity and makes a new one in the same process when a setting such as the font scale or dark mode changes, and by itself shortly after a device's first boot. `current_window` turns null, so end your loop then. `MAIN` runs again for the new activity, and your globals keep what the last run left in them.

CI runs [`examples/android-hello`](../../examples/android-hello), which waits for a window, draws to it and writes to the log, on an x86-64 emulator. `read_asset` has only been type-checked, and nothing has been run on a real device.
