# iOS

`jaic` builds for iPhone and iPad (`aarch64-apple-ios`) and for the iOS simulator on Apple silicon (`aarch64-apple-ios-simulator`) and on Intel Macs (`x86_64-apple-ios-simulator`). `jacket build --target ios-simulator` makes an `.app` the simulator runs, and `jacket build --target ios` makes one for a device. Both build on a Mac with Xcode.

## iOS version

Programs target iOS 16.0. The program and the `.app` declare 16.0 as the oldest release they run on. `jaic` refuses another version in a target name.

## Set up

You need a full Xcode with the iOS platform (the Command Line Tools have no iOS SDK):

```sh
xcodebuild -downloadPlatform iOS      # the SDK and a simulator runtime
xcode-select -s /Applications/Xcode.app
```

`jaic` links against `iPhoneOS.sdk` or `iPhoneSimulator.sdk` in the selected Xcode (`DEVELOPER_DIR` chooses another). If Xcode or the SDK is missing the build stops and says what to install. Nothing falls back to the macOS SDK.

## Build

```sh
jacket build --target ios-simulator
```

This links the program with `jaic -target arm64-apple-ios16.0-simulator` (the simulator takes the CPU of your Mac), writes `target/out/ios-simulator/<profile>/<name>.app` with an `Info.plist`, and signs it ad hoc, which the simulator accepts. The bundle identifier is `dev.jacket.<name>` and the program in the bundle is named after the project.

Put an `ios/` folder next to `jacket.toml` to change the bundle:

- `ios/Info.plist` replaces the generated one. It must name the program in `CFBundleExecutable` (the project's name in lowercase, with `_` for anything but letters and digits) and declare the scene `Extensions/iOS_App` makes (below).
- `ios/Resources/` is copied into the bundle, so an app reads its files from the bundle's folder.

Use `jaic` directly for one program: `jaic -os ios -cpu arm64 -exe app main.jai`, or `jaic -target arm64-apple-ios-simulator -exe app main.jai`.

`jacket check --target ios` type-checks for iOS (`-os ios`) without Xcode.

## A device

```sh
export JACKET_IOS_IDENTITY="Apple Development: Your Name (TEAMID)"
jacket build --target ios
```

An app for a device must be signed with a certificate from your Apple developer account and carry a provisioning profile that names the app and the devices it may run on. Jacket makes neither. It stops with a message that says what is missing:

| Variable | Meaning |
| --- | --- |
| `JACKET_IOS_IDENTITY` | The signing identity, such as `Apple Development: Your Name (TEAMID)`, or its SHA-1. `security find-identity -v -p codesigning` lists the ones in your keychain. |
| `JACKET_IOS_PROFILE` | The `.mobileprovision` file. Default: `ios/embedded.mobileprovision`. |

The profile's bundle identifier has to match the app's: put an `ios/Info.plist` with `CFBundleIdentifier` set to it. Jacket copies the profile into the bundle, reads the entitlements from it, and signs with `codesign`. Install the result on a device with Xcode's Devices window or `xcrun devicectl device install app`.

## The program

`Extensions/iOS_App` starts a UIKit app. Import it without a name, so its `main` is the program's, and give it the procedure to run:

```jai
#import "Basic";
#import "Extensions/iOS_App"(MAIN = app_main);

app_main :: () {
    log_write(.DEFAULT, "game", "hello");
    layer := metal_layer();
}
```

The procedure runs on its own thread with a context and temporary storage. When it returns, the app exits. `print` and `log` write to standard output and error, which `simctl launch --console` shows, and to the unified log (subsystem `jai`, category `stdout` or `stderr`), which `log stream` shows. A full sample is in `examples/ios-hello`: it logs, prints, and clears the screen to red with Metal (`Metal` has the device and layer calls), drawing frames until the system ends the app. See [Extensions/iOS_App](../extensions/ios-app.md).

UIKit, Foundation and QuartzCore are reached through the Objective-C runtime, so the module declares none of them; `Metal` is generated from Apple's headers.

## Run

```sh
xcrun simctl boot "iPhone 17"            # or any device `xcrun simctl list devices` shows
xcrun simctl install booted target/out/ios-simulator/debug/hello.app
xcrun simctl launch --console booted dev.jacket.hello
xcrun simctl spawn booted log stream --predicate 'subsystem == "jai"'
xcrun simctl io booted screenshot hello.png
```

## Test

Checks that need no simulator:

```sh
jacket test --check-only --os ios iOS_App    # type-checks the iOS modules and their tests, from any machine
cargo nextest run --ignore-default-filter -p jacket --test integration -E 'test(/^ios_/)'
```

The second command builds the sample for the simulator and for a device, reads the platform out of the Mach-O file with `vtool`, checks the bundle, its `Info.plist` and its signature with `plutil` and `codesign`, and runs the app in the simulator. When Xcode, its iOS SDKs or a simulator runtime is missing the tests print what is missing and the install command, and with `JACKET_TEST_REQUIRE_TOOLS` set they fail instead.

To run the sample on a simulator by hand, use the script CI uses:

```sh
tools/ci/ios_simulator_smoke.sh examples/ios-hello/target/out/ios-simulator/debug/hello.app
```

It boots an iPhone simulator (or uses the one that is booted), installs the app, waits for the lines the sample logs in the unified log and on the console, and takes a screenshot with `simctl io` to check that the screen is red. The CI job `.github/workflows/ios.yml` runs all of the above on every change to the iOS code.
