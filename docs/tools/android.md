# Android

`jaic` builds for Android on arm64 (`aarch64-linux-android`) and x86-64 (`x86_64-linux-android`). `jacket build --target android` makes a debug-signed APK with both.

## API level

Programs target Android API level 24 (Android 7.0). It is the oldest level the NDK still supports and it has the C library calls the standard library uses. The APK declares 24 as its minimum. `jaic` refuses another level in a target name.

## Set up

You need the Android SDK and NDK. Install them with Android Studio, or with `sdkmanager`:

```sh
sdkmanager "platform-tools" "build-tools;35.0.0" "platforms;android-35" "ndk;27.2.12479018"
```

Then tell the tools where they are:

| Variable | Meaning |
| --- | --- |
| `ANDROID_NDK_HOME` | The NDK folder. `ANDROID_NDK_ROOT` is read when it is not set. |
| `ANDROID_HOME` | The SDK folder. `ANDROID_SDK_ROOT` is read when it is not set. |

The NDK's clang and lld link the program against its sysroot. If the NDK is missing the build fails and says how to install it. Nothing falls back to a host compiler.

The SDK needs `build-tools` (`aapt2`, `zipalign`, `apksigner`) and a `platforms/android-N` folder with `android.jar`. The debug key is `~/.android/debug.keystore`; it is made with `keytool` when it does not exist.

## Build

```sh
jacket build --target android
```

This builds `lib<name>.so` for each ABI with `jaic -os android -shared`, then packs, aligns and signs `target/out/android/<profile>/<name>.apk`. The app id is `dev.jacket.<name>`.

Put an `android/` folder next to `jacket.toml` to change the package:

- `android/AndroidManifest.xml` replaces the generated manifest (a single `NativeActivity` that loads your library).
- `android/res/` is compiled with `aapt2` and added.
- `android/assets/` is packed as the app's assets; read them with `AAssetManager`.

Use `jaic` directly for one library: `jaic -os android -cpu arm64 -shared -exe libapp.so main.jai`.

## App Bundle

```sh
jacket build --target android --bundle
```

This also writes `target/out/android/<profile>/<name>.aab`, next to the APK, for stores that take a bundle. It holds one module, `base`, with the manifest, resources, assets and both libraries, laid out as the [bundle format](https://developer.android.com/guide/app-bundle/app-bundle-format) says. It needs `jarsigner` from a JDK (the same JDK that makes the debug key) and signs with the debug key. Upload a bundle signed with your own key to a store; this one is for testing, with [`bundletool`](https://github.com/google/bundletool/releases): `bundletool validate --bundle=hello.aab` accepts it and `bundletool build-apks` makes a split for each CPU. The manifest carries `versionCode` 1 and `versionName` 1.0, which a bundle needs.

`jacket check --target android` type-checks for Android (`-os android`) without an SDK or NDK.

## The program

`Extensions/Android_App` starts a native activity. Import it with the procedure to run:

```jai
#import "Basic";
App :: #import "Extensions/Android_App"(MAIN = app_main);

app_main :: () {
    App.log_write(.INFO, "jai", "hello");
}
```

The procedure runs on its own thread with a context and temporary storage. When it returns, the activity finishes. `print` and `log` write to logcat. It also waits for the window, reads assets and writes to the log ([docs](../extensions/android-app.md)); `Android` holds only the NDK bindings. A full sample is in `examples/android-hello`.

## Run

```sh
adb install -r target/out/android/debug/hello.apk
adb shell am start -n dev.jacket.hello/android.app.NativeActivity
adb logcat -s jai
```

## Tests

`jacket test --check-only --os android` type-checks the standard library's tests for Android. Tests of desktop windowing, OpenGL, SDL, desktop audio, file watching and shared memory are skipped there with `skip_on(.ANDROID)`.

The emulator job in `.github/workflows/android-emulator.yml` boots an x86-64 emulator, installs the sample, starts it and looks for its line in `adb logcat`.
