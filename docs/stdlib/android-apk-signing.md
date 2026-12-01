# Android APK signing

`Android/Toolchain` signs APKs with its own APK signature scheme v2 code (`apk_sign`, `apk_sign2`), checks them with `apk_verify`, and drives the SDK's `keytool` and `apksigner` for the command-line build mode.

## Verification

`apk_verify` (`stdlib/internal/android-toolchain/apk-signing-orchestration.jai`) returns `true` only when every signer in the v2 block verifies. For each signer:

1. its public key is an ECDSA key,
2. its signature over the signed data verifies,
3. its content digest equals the APK's (`apk_compute_digest_libressl`),
4. its first certificate is one well-formed DER X.509 certificate (`x509_check_certificate` in `x509-structure.jai`),
5. that certificate's public key is the signer's.

As on Android, the certificate's own signature, dates and chain are not checked; self-signed and expired certificates are accepted. A malformed block or certificate logs an error and fails an assertion, like the module's other malformed-input paths. A failed check logs an error and returns `false`.

The framing (`apk-signing-framing.jai`) reads every signer: `apk_v2_read_container` returns one `Apk_Signing_Block_V2` per signer. The public `apk_read_signing_block_v2` still accepts exactly one signer (`Apk_Signing_Block_V2.signers_count`), as the API spec says. Only ECDSA with SHA-256 is supported; a signer with another algorithm makes the block malformed.

## Keystore passwords

Passwords never go on a command line, where every user of the machine can read them. `android_run_with_password` (`tool-password.jai`) sets `JACKET_ANDROID_KEYSTORE_PASSWORD` in this process's environment, runs the tool, and removes it. The tools are told where to look:

```text
keytool -genkeypair ... -storepass:env JACKET_ANDROID_KEYSTORE_PASSWORD -keypass:env JACKET_ANDROID_KEYSTORE_PASSWORD
apksigner sign ... --ks-pass env:JACKET_ANDROID_KEYSTORE_PASSWORD --key-pass env:JACKET_ANDROID_KEYSTORE_PASSWORD
```

The environment is shared by all threads, so two signing tools started at once with different passwords race. Argument lists are built by `jks_keytool_arguments` and `android_build_signer_arguments`.

## libcrypto

The signer and `apk_verify` call OpenSSL 3's libcrypto through EVP. `crypto-provider.jai` opens it at run time, the first time a key is parsed (`android_crypto_load`), so only programs that sign or verify need it; a Gradle or command-line build never loads or links it. The system loader finds it by name:

| OS | Library | Search path |
| --- | --- | --- |
| macOS | `libcrypto.3.dylib` | `DYLD_FALLBACK_LIBRARY_PATH` (Homebrew: `$(brew --prefix openssl@3)/lib`) |
| Linux | `libcrypto.so.3` | the system's library folders, `LD_LIBRARY_PATH` |
| Windows | `libcrypto-3-x64.dll` (`-arm64` on ARM) | `PATH` |

When it is missing, signing logs the library name and an install hint and fails. A new EVP call needs a field in `Crypto_Library`, a `crypto_bind` line in `android_crypto_load`, and a wrapper.

## Tests

- `stdlib/Android/Toolchain/tests/build-api.jai` builds a program that calls `android_generate_apk`, with no libcrypto present.
- `stdlib/Android/Toolchain/tests/keystore-password.jai` runs shell-script stand-ins for `keytool`, `aapt2`, `zipalign` and `apksigner`, and checks that the password is in their environment and not their arguments. It runs under `jacket test`.
- `stdlib/Android/tests/driven/apk-verify/tamper.jai` signs APKs and checks `apk_verify` against copies with a changed signature, content, certificate key or certificate, and with a second signer. It needs OpenSSL 3's libcrypto, so it runs through a developer check, which puts the library's folder on the loader's search path:

```bash
PYTHONPATH=tools python3 tools/developer_checks/check_android_apk_signing.py
```

- `stdlib/Android/tests/driven/apk-signing/` checks the framing, the content digest, the readers' accepted and rejected blocks, and signing with a PKCS#8 key and with a JKS keystore. `main.jai` calls the module's internal procedures, so its check copies the standard library (internal modules can only be imported from inside it), loads `main.jai` into the copy's `Android/Toolchain` and builds `run.jai` with `JAIC_STDLIB` set to the copy; `crypto.jai` uses the public API. The check writes every fixture first, without the Jai code: the v2 block and digest from its own Python encoding of the scheme, the keys, certificate and ECDSA signature with `openssl`, and the keystore with `keytool`. It then compares the signer, signed data and APK that `crypto.jai` wrote with its own encoding and verifies their signatures with `openssl`:

```bash
PYTHONPATH=tools python3 tools/developer_checks/check_android_apk_signing_driven.py
```

It finds the JDK through `JAVA_HOME` (or `java_home` on macOS). To add a case, append it to the matching list in `reader_cases`, `structure_cases` or `digest_vectors`; each `.bin` fixture is `u32` counts and `u32`-length-prefixed values in the order the tests read them.

## What it relies on

- OpenSSL 3's libcrypto, loaded at run time by handmade builds and the signing procedures; nothing in the repository ships it.
- `openssl` (key generation with `android_generate_signing_key_direct`), a JDK's `keytool`, and the SDK's build tools for the command-line mode.

## Changing it

- A new signature algorithm needs the framing to accept its id, `apk_v2_verify_signer` to verify it, and `apk_sign2` to produce it.
- A new tool that takes a password: build its arguments to name the variable, and run it with `android_run_with_password`.
