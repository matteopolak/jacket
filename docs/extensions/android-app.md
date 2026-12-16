# Android_App

`#import "Extensions/Android_App"` is for an app that is one native activity (`jacket build --target android`). It waits for the window, reads assets and writes to the system log. It is built on `Android`, the NDK bindings, and builds only for Android.

Import the module with the app's procedure as `MAIN`. It defines the entry point the system calls and runs `MAIN` on its own thread once the activity is in the foreground; when `MAIN` returns, the activity finishes. `WAIT_FOR_FOREGROUND = false` calls `MAIN` without waiting for the foreground.

```jai
#import "Basic";
Android :: #import "Android";
App :: #import "Extensions/Android_App"(MAIN = app_main);

app_main :: () {
    App.log_write(.INFO, "game", "waiting for the window");

    window := App.wait_for_window();
    if !window return;

    width := Android.ANativeWindow_getWidth(window);
    App.log_write(.INFO, "game", tprint("the window is % wide", width));
}
```

| Procedure | What it does |
| --- | --- |
| `wait_for_window()` | Blocks until the app has a window; null when the activity is destroyed first. |
| `current_window()` | The window now, or null when there is none. |
| `read_asset(name)` | The bytes of a file from `android/assets`, and whether it was found. |
| `log_write(priority, tag, text)` | Writes a line to the system log (`adb logcat -s tag`). |

The window belongs to the system: it can be taken away when the app goes to the background, so look it up again with `current_window` instead of keeping it.

Nothing here has been run on a device or an emulator; it is type-checked with `jacket check --target android`.
