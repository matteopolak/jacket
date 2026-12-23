# iOS

jacket makes iPhone and iPad apps on a Mac with Xcode. `jacket build --target ios-simulator` produces an `.app` for the simulator, and `--target ios` one for a device. The app runs on iOS 16.0 or later, and `jaic` refuses a target that names another version.

## Xcode

The Command Line Tools have no iOS SDK, so this takes a full Xcode with the iOS platform downloaded:

```sh
xcodebuild -downloadPlatform iOS      # the SDK and a simulator runtime
xcode-select -s /Applications/Xcode.app
```

The build links against the SDK of the selected Xcode, or of the one `DEVELOPER_DIR` points at. `jacket check --target ios` type-checks for iOS without any of this, on Linux and Windows too.

## The app

An app starts from `Extensions/iOS_App`, imported without a name so that the module's `main` becomes the program's:

```jai fragment
#import "Basic";
#import "Extensions/iOS_App"(MAIN = app_main);

app_main :: () {
    log_write(.DEFAULT, "game", "hello");
}
```

The module hands the main thread to UIKit, makes a window with a Metal layer in it, and runs your procedure on a thread of its own, so it can loop without stalling the system. When the procedure returns, the app exits. What you `print` or `log` goes to standard output and error and also to the unified log, under the subsystem `jai`. [iOS_App](../extensions/ios-app.md) has the procedures for the layer and the log, and `examples/ios-hello` is a whole app that clears the screen to red with `Metal`.

## The simulator

```sh
jacket build --target ios-simulator
```

The result is `target/out/ios-simulator/<profile>/<name>.app`, built for your Mac's CPU and signed ad hoc, which the simulator accepts. To install and start the sample:

```sh
xcrun simctl boot "iPhone 17"            # any device `xcrun simctl list devices` shows
xcrun simctl install booted target/out/ios-simulator/debug/hello.app
xcrun simctl launch --console booted dev.jacket.hello
```

`launch --console` shows standard output and error. The unified log and a screenshot come from these:

```sh
xcrun simctl spawn booted log stream --predicate 'subsystem == "jai"'
xcrun simctl io booted screenshot hello.png
```

## A device

A device only runs an app signed with a certificate from an Apple developer account, carrying a provisioning profile that names the app and the devices it may run on. You make both in Xcode or on developer.apple.com, and jacket is told where they are:

```sh
export JACKET_IOS_IDENTITY="Apple Development: Your Name (TEAMID)"
jacket build --target ios
```

`security find-identity -v -p codesigning` lists the identities in your keychain. The profile is read from `ios/embedded.mobileprovision`, or from the file in `JACKET_IOS_PROFILE`. jacket copies it into the app, takes the entitlements from it and signs with `codesign`. Install the app with Xcode's Devices window or `xcrun devicectl device install app`.

## Changing the bundle

The program in the bundle is named after the project, in lower case with `_` for anything but letters and digits, and the bundle identifier is `dev.jacket.` followed by the same name with `-` for `_`. An `ios` folder beside `jacket.toml` changes this. The files in `ios/Resources` are copied into the bundle, and `ios/Info.plist` replaces the generated one, which you need for a device when your profile is for another identifier. A plist of your own has to name the program in `CFBundleExecutable` and keep the [scene declaration](../extensions/ios-app.md) the module relies on.

For a program without the bundle, ask `jaic`: `jaic -target arm64-apple-ios-simulator -exe app main.jai` for the simulator on Apple silicon (`x86_64-apple-ios-simulator` on an Intel Mac), or `jaic -os ios -cpu arm64 -exe app main.jai` for a device.
