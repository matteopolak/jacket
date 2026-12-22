# Android

`jacket build --target android` turns a project into an APK holding a native library for arm64 and one for x86-64, signed with the Android debug key so that it installs straight away. There is no Java or Kotlin in it: the app is a single `NativeActivity` that loads your library.

## The SDK and NDK

You need the Android SDK, the NDK and a JDK, version 17 or newer. The SDK supplies `aapt2`, `zipalign`, `apksigner` and the platform's `android.jar`, the NDK's clang links the program, and the JDK makes the debug key in `~/.android/debug.keystore` if you don't have one yet. jacket looks for the SDK in `ANDROID_HOME` (or `ANDROID_SDK_ROOT`) and the NDK in `ANDROID_NDK_HOME` (or `ANDROID_NDK_ROOT`), and stops with the command to install what's missing.

On Linux x86-64 a script in the repository downloads the versions jacket is tested with, checks them against their published hashes and prints the variables to set:

```sh
python3 tools/ci/install_android_sdk.py ~/android-sdk
```

Elsewhere, Android Studio or `sdkmanager` can install the same things:

```sh
sdkmanager "platform-tools" "build-tools;35.0.0" "platforms;android-35" "ndk;27.2.12479018"
```

## The app

An app starts from `Extensions/Android_App`, which you give the procedure to run. This is the sample in `examples/android-hello`, shortened:

```jai fragment
#import "Basic";
App :: #import "Extensions/Android_App"(MAIN = app_main);

app_main :: () {
    App.log_write(.INFO, "jai", "hello");
}
```

There is no `main`. The module provides the entry point Android calls and runs your procedure on a thread of its own, and when the procedure returns the activity finishes. `print` and `log` go to logcat under the tag `jai`. [Android_App](../extensions/android-app.md) has the procedures for the window and the app's assets. The sample goes on to create an OpenGL ES context with `Android/EGL` and clear the screen to red with `Android/GLES`. Those modules, like `Android` and `Android/AAudio`, are [generated bindings](../maintainers/tools/native-bindings.md) to the NDK.

## Building

In the sample's folder:

```sh
jacket build --target android
```

```text
  building   arm64-v8a (arm64)
  building   x86_64 (x64)
  apk        target/out/android/debug/hello.apk
```

`--release` builds an optimized APK into `target/out/android/release`. The file is named after the project, and the app's id is `dev.jacket.` followed by that name, in lower case and with anything but letters and digits turned into `_`. It runs on Android 7.0 (API level 24) and later, and `jaic` refuses a target that names another level.

An `android` folder beside `jacket.toml` changes what goes into the package. `android/res` is compiled with `aapt2`, `android/assets` is packed as the app's assets, and `android/AndroidManifest.xml` replaces the generated manifest. A manifest of your own has to name your library, `hello` here, in the activity's `android.app.lib_name`.

The APK is signed with the debug key and no other, so sign it again with your own before giving it to anyone. `--bundle` also writes an [Android App Bundle](https://developer.android.com/guide/app-bundle/app-bundle-format) beside the APK, for stores that take one. It is signed with the same key, using the JDK's `jarsigner`, and carries `versionCode` 1 and `versionName` 1.0.

To type-check for Android on a machine without the SDK or NDK, use `jacket check --target android`. For one library without any packaging, ask `jaic`:

```sh
jaic -os android -cpu arm64 -shared -exe libapp.so main.jai
```

## Running it

`jacket run` doesn't start Android apps. Install the APK with `adb` and read what it logs:

```sh
adb install -r target/out/android/debug/hello.apk
adb shell am start -n dev.jacket.hello/android.app.NativeActivity
adb logcat -s jai
```

Without a device, the script the repository's CI uses boots a headless emulator, installs the sample, waits for its log lines and checks a screenshot for the red frame. It needs `/dev/kvm` to be quick; on the emulator's software CPU booting takes tens of minutes.

```sh
tools/ci/android_emulator_smoke.sh examples/android-hello/target/out/android/debug/hello.apk
```
