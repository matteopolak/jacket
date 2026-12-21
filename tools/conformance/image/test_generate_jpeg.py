"""generate_jpeg.py builds libjpeg-turbo's cjpeg and djpeg itself, and says how to install what it needs."""

import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent / "generate_jpeg.py"


class Prerequisites(unittest.TestCase):
    def run_without(self, tool):
        """Runs the script with a PATH that holds everything but `tool`."""
        with tempfile.TemporaryDirectory() as bin:
            for name in ("git", "cmake", "sh", "cc", "c++", "make", "ninja", "python3"):
                found = subprocess.run(["which", name], capture_output=True, text=True, encoding="utf-8").stdout.strip()
                if found and name != tool:
                    os.symlink(found, Path(bin) / name)
            env = dict(os.environ, PATH=bin)
            return subprocess.run([sys.executable, str(SCRIPT)], capture_output=True, text=True, env=env, encoding="utf-8")

    def test_a_missing_cmake_names_how_to_install_it(self):
        result = self.run_without("cmake")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("cmake", result.stderr)
        self.assertIn("install", result.stderr)

    def test_a_missing_git_names_how_to_install_it(self):
        result = self.run_without("git")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("git", result.stderr)
        self.assertIn("install", result.stderr)

    def test_the_output_is_a_folder_of_the_output_directory(self):
        source = SCRIPT.read_text(encoding="utf-8")
        self.assertIn('output_dir("image-conformance", "jpeg")', source)


if __name__ == "__main__":
    unittest.main()
