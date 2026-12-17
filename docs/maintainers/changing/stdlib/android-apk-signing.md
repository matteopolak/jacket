# Changing Android APK signing

Notes for changing the code behind [Android APK signing](../../../stdlib/android-apk-signing.md).

## Tests

- `stdlib/Android/Toolchain/tests/build-api.jai` builds a program that calls `android_generate_apk`, with no libcrypto present.
- `stdlib/Android/Toolchain/tests/keystore-password.jai` runs shell-script stand-ins for `keytool`, `aapt2`, `zipalign` and `apksigner`. It checks that the password is in their environment and not their arguments. It runs under `jacket test`.
