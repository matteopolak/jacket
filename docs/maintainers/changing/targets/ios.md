# Changing iOS

Notes for changing the code behind [iOS](../../../targets/ios.md).

## Where things are

- `jaic` knows iOS as `TargetOs::IOS` (`Operating_System_Tag.IOS`). A device is `TargetAbi::Apple`, like macOS, and the simulator is `TargetAbi::AppleSimulator`; `Target::is_apple` is true for both and `is_macos` and `is_ios` tell them apart. The triple carries the iOS version (`IOS_MIN_VERSION`), and LLVM writes the Mach-O `LC_BUILD_VERSION` (platform `IOS` or `IOSSIMULATOR`) from it. Only the LLVM backend compiles for iOS: the direct and Cranelift backends refuse it and the build goes on with LLVM.
- `crates/jaic-toolchain/src/apple.rs` finds the iOS SDK in the selected Xcode (`ios_sdk`), and `linker.rs` links through Apple's `cc` with `--target` and `-isysroot`. `crates/jaic-native/src/link.rs` takes the frameworks (`#library,system "UIKit"`) from the SDK's `System/Library/Frameworks`.
- `crates/jacket/src/ios/` builds the `.app`: the `Info.plist` (`plist.rs`), the resources and the signature.
- The standard library's `OS == .MACOS` conditions that mean "Darwin" are `OS == .MACOS || OS == .IOS`. The POSIX declarations are the macOS ones; where the macOS SDK spells a symbol differently (`syslog$DARWIN_EXTSN`) a program for iOS must not call it, and regenerating the POSIX bindings from the iOS SDK would give iOS its own file.
- `stdlib/internal/runtime/system-log-output` queues the lines of `print` for the Android log and for the iOS unified log (`internal/runtime/os-log`, which builds the argument buffer `os_log` makes and finds `_os_log_impl` with `dlsym`).

## Tests

`jacket test --check-only --os ios iOS_App` type-checks the module and the standard library modules an app uses. A file with `// test: only(.IOS) check_only` is built that way from any host.

The Rust tests in `crates/jacket/tests/ios_real.rs` use the selected Xcode, so they run only on a Mac with its iOS platform installed, and fail there when `JACKET_TEST_REQUIRE_TOOLS` is set. `.config/nextest.toml` leaves them out of the default CI run; the job in `.github/workflows/ios.yml` runs them with the Xcode pinned in `.github/pins.json`, runs the sample on a simulator (`tools/ci/ios_simulator_smoke.sh`) and uploads the screenshot.

## What is left

UIKit and Foundation are not generated from the SDK headers yet: the module reaches them through the Objective-C runtime. They need Objective-C class generation in `tools/bindings/generator` and the iOS SDK pinned beside the macOS one in `tools/bindings/sources.json`.
