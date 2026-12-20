# Changing Android

Notes for changing the code behind [Android](../../../targets/android.md).

## Tests

`jacket test --check-only --os android` type-checks the standard library's tests for Android. Tests of desktop windowing, OpenGL, SDL, desktop audio, file watching and shared memory are skipped there with `skip_on(.ANDROID)`.

A file below `tests/` is a test only when it has `@test` procedures or ends with expected output (`//= exit 0`). Code that builds only for Android is a golden test with `// test: only(.ANDROID) check_only` (see `stdlib/Extensions/Android_App/tests/app.jai`), which `--os android` type-checks from any host.

The Rust tests in `crates/jacket/tests/android_real.rs` use the real SDK, NDK and bundletool, so `.config/nextest.toml` leaves them out of the default CI run. The job in `.github/workflows/android.yml` installs the versions pinned in `.github/pins.json` (`tools/ci/install_android_sdk.py`), runs them, type-checks the Android modules, and runs the sample on an x86-64 emulator (`tools/ci/android_emulator_smoke.sh`), which looks for the lines it logs in `adb logcat` and checks a screenshot. To move to newer tools, change the pins and run `tools/ci/install_android_sdk.py` again.
