# iOS_App

`Extensions/iOS_App` is for an iPhone or iPad app, built with `jacket build --target ios-simulator` or `--target ios`. It starts UIKit, makes a window with a Metal layer and writes to the unified log, and it builds only for iOS.

You import it without a name and give it your app's procedure as `MAIN`. The module defines the program's `main`, which hands the main thread to UIKit (`UIApplicationMain`); UIKit makes the window and calls back into the module, which runs `MAIN` on a thread of its own so the main thread's run loop is never blocked, and exits the app when `MAIN` returns.

```jai no_run
#import "Basic";
#import "Extensions/iOS_App"(MAIN = app_main);

// An example needs a `main` to build by itself; an app importing the module as above gets the module's.
main :: () {}

app_main :: () {
    log_write(.DEFAULT, "game", "the app is up");

    size := drawable_size();
    log_write(.DEFAULT, "game", tprint("% by % pixels", size.width, size.height));
}
```

| Procedure | What it does |
| --- | --- |
| `metal_layer()` | the `CAMetalLayer` filling the screen; give it a device with `Metal` and draw into `nextDrawable` |
| `drawable_size()` | the size of its drawables in pixels |
| `push_autorelease_pool()`, `pop_autorelease_pool(pool)` | a pool per frame, since the thread running `MAIN` has none, so that drawables and other objects are freed when you pop it |
| `log_write(level, category, text)` | a line in the unified log, read with `log stream --predicate 'category == "game"'` |

The app has one window scene, declared in `Info.plist`. `jacket build` writes that file, and if you keep your own `ios/Info.plist` it has to keep `UIApplicationSceneManifest` with `JaiSceneDelegate` as the scene delegate, since UIKit refuses an app built with a current SDK that has none. The module doesn't declare UIKit but sends messages to its classes through the Objective-C runtime, and touch input, rotation and other lifecycle events aren't handled yet.
