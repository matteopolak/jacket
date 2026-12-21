# iOS_App

`#import "Extensions/iOS_App"` is for an iPhone or iPad app (`jacket build --target ios-simulator`, `--target ios`). It starts UIKit, makes a window with a Metal layer, and writes to the unified log. It builds only for iOS.

Import the module without a name and give it the app's procedure as `MAIN`. The module defines the program's `main`, which hands the main thread to UIKit (`UIApplicationMain`); UIKit makes the window and calls the module back, and the module runs `MAIN` on its own thread, so the app never blocks the main thread's run loop. When `MAIN` returns, the app exits.

```jai
#import "Basic";
#import "Extensions/iOS_App"(MAIN = app_main);

// An example needs a `main` of its own to build; an app that imports the module as above gets the module's.
main :: () {}

app_main :: () {
    log_write(.DEFAULT, "game", "the app is up");

    size := drawable_size();
    log_write(.DEFAULT, "game", tprint("% by % pixels", size.width, size.height));
}
```

| Procedure | What it does |
| --- | --- |
| `metal_layer()` | The `CAMetalLayer` that fills the screen. Give it a device with `Metal`, then draw into `nextDrawable`. |
| `drawable_size()` | The size of the layer's drawables in pixels. |
| `push_autorelease_pool()`, `pop_autorelease_pool(pool)` | An autorelease pool for a frame: the thread running `MAIN` has none of its own, so objects such as drawables are freed when you pop one. |
| `log_write(level, category, text)` | Writes a line to the unified log (`log stream --predicate 'category == "game"'`). |

The app has one window scene, and its `Info.plist` declares it: `jacket build` writes the plist, and an `ios/Info.plist` of your own must keep `UIApplicationSceneManifest` with `JaiSceneDelegate` as the scene's delegate class (UIKit refuses an app built with a current SDK that has none).

The module does not declare UIKit: it sends messages to its classes through the Objective-C runtime. Touch input, rotation and the app's other lifecycle events are not handled yet.
