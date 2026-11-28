#!/usr/bin/env python3
"""Run the Android APK signing tests against OpenSSL's libcrypto, with keys made by `openssl`.

`stdlib/Android/tests/driven/apk-verify/tamper.jai` builds APKs with the Android toolchain's handmade mode, which signs
them with the module's own APK v2 signer, and checks that `apk_verify` accepts them and rejects copies with a changed
signature, content, certificate key or certificate, and a second signer that does not verify. The toolchain loads
OpenSSL 3's libcrypto at run time; the check puts its folder on the loader's search path.

Needs OpenSSL with its library and the `openssl` command; it stops with an install hint when either is missing.
"""
import shutil
import tempfile
from pathlib import Path

from developer_checks.check_android_jks import crypto_environment, openssl
from developer_checks.dev_common import ROOT, cargo_binary, labeled_runner, output_dir

run = labeled_runner("Android APK signing")

TEST = ROOT / "stdlib/Android/tests/driven/apk-verify/tamper.jai"


def main():
    if not shutil.which("openssl"):
        raise RuntimeError("Android APK signing needs the `openssl` command: install OpenSSL")
    _, libdir = openssl()
    jaic = cargo_binary("jaic")
    executable = output_dir("android-apk-signing-tamper")
    run([jaic, TEST, "-exe", executable])
    with tempfile.TemporaryDirectory() as scratch:
        run([executable, str(Path(scratch))], "ok\n", stderr=None, env=crypto_environment(libdir))
    print("Android APK signing: apk_verify accepted the handmade APKs and rejected every changed copy")


if __name__ == "__main__":
    main()
