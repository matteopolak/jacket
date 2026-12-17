# Changing Android

Notes for changing the code behind [Android](../../../targets/android.md).

## Tests

`jacket test --check-only --os android` type-checks the standard library's tests for Android. Tests of desktop windowing, OpenGL, SDL, desktop audio, file watching and shared memory are skipped there with `skip_on(.ANDROID)`.

The emulator job in `.github/workflows/android-emulator.yml` boots an x86-64 emulator, installs the sample, starts it and looks for its line in `adb logcat`.
