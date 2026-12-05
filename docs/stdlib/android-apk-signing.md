# Android APK signing

`Android/Toolchain` builds and signs APKs through `android_generate_apk`. The command-line mode drives the SDK's `keytool` and `apksigner`. The handmade mode signs in this program with APK signature scheme v2. The code behind them is in `stdlib/internal/android-toolchain`.

## Keystore passwords

Passwords never go on a command line, where every user of the machine can read them. `Tc_android_run_with_password` sets `JACKET_ANDROID_KEYSTORE_PASSWORD` in this process's environment, runs the tool, and removes the variable. The tools are told where to look:

```text
keytool -genkeypair ... -storepass:env JACKET_ANDROID_KEYSTORE_PASSWORD -keypass:env JACKET_ANDROID_KEYSTORE_PASSWORD
apksigner sign ... --ks-pass env:JACKET_ANDROID_KEYSTORE_PASSWORD --key-pass env:JACKET_ANDROID_KEYSTORE_PASSWORD
```

The environment is shared by all threads, so two signing tools started at once with different passwords race.

## libcrypto

The handmade signer calls OpenSSL 3's libcrypto through EVP. `crypto-provider.jai` opens it at run time, the first time a key is parsed. A Gradle or command-line build never loads or links it. The system loader finds it by name:

| OS | Library | Search path |
| --- | --- | --- |
| macOS | `libcrypto.3.dylib` | `DYLD_FALLBACK_LIBRARY_PATH` (Homebrew: `$(brew --prefix openssl@3)/lib`) |
| Linux | `libcrypto.so.3` | the system's library folders, `LD_LIBRARY_PATH` |
| Windows | `libcrypto-3-x64.dll` (`-arm64` on ARM) | `PATH` |

When the library is missing, signing logs the library name and an install hint, then fails.

## Tests

- `stdlib/Android/Toolchain/tests/build-api.jai` builds a program that calls `android_generate_apk`, with no libcrypto present.
- `stdlib/Android/Toolchain/tests/keystore-password.jai` runs shell-script stand-ins for `keytool`, `aapt2`, `zipalign` and `apksigner`. It checks that the password is in their environment and not their arguments. It runs under `jacket test`.
