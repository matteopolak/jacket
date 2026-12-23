"""The macOS release check of what a program or library links, with an `otool` that prints what the test says."""

import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).with_name("macos_links_only_system.sh")
SYSTEM = "/usr/lib/libSystem.B.dylib"
ID = "@rpath/libjaic_backend.dylib"


@unittest.skipIf(os.name == "nt" or not shutil.which("bash"), "a macOS check, run by bash")
class Linkage(unittest.TestCase):
    def check(self, links: list[str], own: str = "") -> int:
        with tempfile.TemporaryDirectory() as tools:
            listed = "".join(f"\\t{name} (compatibility version 1.0.0, current version 1.0.0)\\n"
                             for name in ([own] if own else []) + links)
            otool = Path(tools) / "otool"
            otool.write_text(f"#!/bin/sh\necho \"$2:\"\nif [ \"$1\" = -L ]; then printf '{listed}'\n"
                             f"elif [ -n '{own}' ]; then echo '{own}'; fi\n", encoding="utf-8", newline="\n")
            otool.chmod(0o755)
            environment = dict(os.environ, PATH=f"{tools}{os.pathsep}{os.environ['PATH']}")
            return subprocess.run(["bash", str(SCRIPT), "image"], env=environment, capture_output=True,
                                  check=False).returncode

    def test_a_library_of_the_system_and_the_file_s_own_name_pass(self):
        self.assertEqual(self.check([SYSTEM]), 0)
        self.assertEqual(self.check([SYSTEM], own=ID), 0)

    def test_a_library_outside_the_system_fails(self):
        for link in ("/opt/homebrew/lib/libzstd.1.dylib", "/usr/local/lib/libzstd.1.dylib", "@rpath/libc++.1.dylib"):
            with self.subTest(link):
                self.assertEqual(self.check([SYSTEM, link]), 1)
                self.assertEqual(self.check([SYSTEM, link], own=ID), 1)


if __name__ == "__main__":
    unittest.main()
