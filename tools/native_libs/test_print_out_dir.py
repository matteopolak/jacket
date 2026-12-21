"""The scripts print the folders `jaic` links the native libraries from, for shell steps to capture."""

import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from native_libs import build_native_libs as builder
from native_libs import http_native
from toolkit.repo import ROOT


def run(script: str, *args: str) -> str:
    """The script's stdout, run from another folder."""
    with tempfile.TemporaryDirectory() as elsewhere:
        return subprocess.run(
            [sys.executable, str(ROOT / "tools/native_libs" / script), *args],
            cwd=elsewhere, text=True, capture_output=True, check=True, encoding="utf-8",
        ).stdout.strip()


class PrintOutDir(unittest.TestCase):
    def test_build_native_libs_prints_this_checkouts_folder(self):
        self.assertEqual(run("build_native_libs.py", "--print-out-dir"), str(builder.output_dir()))

    def test_it_prints_the_folder_of_the_platform_asked_for(self):
        self.assertEqual(run("build_native_libs.py", "--print-out-dir", "--platform", "linux-x64"), str(builder.output_dir("linux-x64")))

    def test_http_native_prints_where_it_builds_by_default(self):
        self.assertEqual(run("http_native.py", "--print-default-out"), str(http_native.default_output()))
        self.assertEqual(Path(http_native.default_output()).parent.name, "http-native")


if __name__ == "__main__":
    unittest.main()
