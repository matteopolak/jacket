# Android APK signing

`Android/Toolchain` signs APKs with its own APK signature scheme v2 code (`apk_sign`, `apk_sign2`), checks them with `apk_verify`, and drives the SDK's `keytool` and `apksigner` for the command-line build mode.

## Keystore passwords

Passwords never go on a command line, where every user of the machine can read them. `android_run_with_password` (`tool-password.jai`) sets `JACKET_ANDROID_KEYSTORE_PASSWORD` in this process's environment, runs the tool, and removes it. The tools are told where to look:

```text
keytool -genkeypair ... -storepass:env JACKET_ANDROID_KEYSTORE_PASSWORD -keypass:env JACKET_ANDROID_KEYSTORE_PASSWORD
apksigner sign ... --ks-pass env:JACKET_ANDROID_KEYSTORE_PASSWORD --key-pass env:JACKET_ANDROID_KEYSTORE_PASSWORD
```

The environment is shared by all threads, so two signing tools started at once with different passwords race. Argument lists are built by `jks_keytool_arguments` and `android_build_signer_arguments`.

## How to change it

- A new tool that takes a password: build its arguments to name the variable, and run it with `android_run_with_password`.

## Tests

- `stdlib/Android/Toolchain/tests/keystore-password.jai` runs shell-script stand-ins for `keytool`, `aapt2`, `zipalign` and `apksigner`, and checks that the password is in their environment and not their arguments. It runs under `jacket test`.

## Dependencies

- A JDK's `keytool` and the SDK's build tools for the command-line mode.
