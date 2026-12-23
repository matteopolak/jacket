"""tools/ci/android_emulator_smoke.sh against an SDK whose `adb` stops answering."""

import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).with_name("android_emulator_smoke.sh")

# An emulator is already running; every call but the one that hangs answers as a booted device does.
ADB = """#!/usr/bin/env bash
if [[ "$*" == "$HANG"* ]]; then exec sleep 60; fi
case "$*" in
  devices) echo 'emulator-5554	device' ;;
  *getprop*) echo 1 ;;
esac
"""


def fake_sdk(root: Path) -> Path:
    for path, text in {
        "platform-tools/adb": ADB,
        "emulator/emulator": "#!/bin/sh\n",
        "cmdline-tools/latest/bin/avdmanager": "#!/bin/sh\n",
        "build-tools/35.0.0/aapt2": "#!/bin/sh\necho dev.jacket.hello\n",
    }.items():
        file = root / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(text, encoding="utf-8")
        file.chmod(0o755)
    return root


@unittest.skipUnless(sys.platform == "linux", "the script runs on the Linux runner")
class HangingDeviceTests(unittest.TestCase):
    def test_a_call_that_does_not_answer_fails_the_check_and_is_named(self):
        for hang in ("wait-for-device", "shell getprop", "install", "shell am start", "logcat -d -s", "exec-out"):
            with self.subTest(hang=hang), tempfile.TemporaryDirectory() as scratch:
                scratch = Path(scratch)
                apk = scratch / "hello.apk"
                apk.write_bytes(b"")
                env = {**os.environ, "ANDROID_HOME": str(fake_sdk(scratch / "sdk")), "HANG": hang,
                       "TMPDIR": str(scratch), "ADB_SECONDS": "1", "BOOT_SECONDS": "1"}
                if hang == "exec-out":
                    # The app has to look drawn for the script to get as far as the screenshot.
                    adb = scratch / "sdk/platform-tools/adb"
                    adb.write_text(ADB.replace("case \"$*\" in\n", "case \"$*\" in\n  'logcat -d -s'*) printf '%s\\n' "
                                   "'JAI_ANDROID_HELLO: hello from Jai' 'JAI_ANDROID_HELLO: and through print' "
                                   "'JAI_ANDROID_ERRNO: NOT_FOUND' 'JAI_ANDROID_DREW' ;;\n"), encoding="utf-8")
                done = subprocess.run(["bash", str(SCRIPT), str(apk)], env=env, capture_output=True, text=True,
                                      timeout=40, encoding="utf-8")
                self.assertNotEqual(done.returncode, 0, done.stdout + done.stderr)
                self.assertIn(f"`adb {hang}", done.stderr)
                limit = 5 if hang == "install" else 1
                self.assertIn(f"did not answer within {limit}s", done.stderr)


if __name__ == "__main__":
    unittest.main()
