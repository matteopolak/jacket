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


class BuiltPrograms(unittest.TestCase):
    def setUp(self):
        sys.path.insert(1, str(SCRIPT.parent.parent.parent))
        sys.path.insert(1, str(SCRIPT.parent))
        import generate_jpeg

        self.generate_jpeg = generate_jpeg

    def test_a_program_is_found_with_the_suffix_the_platform_gives_it(self):
        with tempfile.TemporaryDirectory() as build:
            (Path(build) / "cjpeg-static.exe").write_bytes(b"")
            found = self.generate_jpeg.built_program(Path(build), "cjpeg-static", ".exe")
            self.assertEqual(found.name, "cjpeg-static.exe")

    def test_a_multi_configuration_build_keeps_its_programs_in_release(self):
        with tempfile.TemporaryDirectory() as build:
            (Path(build) / "Release").mkdir()
            (Path(build) / "Release" / "djpeg-static.exe").write_bytes(b"")
            found = self.generate_jpeg.built_program(Path(build), "djpeg-static", ".exe")
            self.assertEqual(found.parent.name, "Release")

    def test_a_program_the_build_did_not_write_is_named(self):
        with tempfile.TemporaryDirectory() as build:
            with self.assertRaises(SystemExit) as stopped:
                self.generate_jpeg.built_program(Path(build), "cjpeg-static", ".exe")
            self.assertIn("cjpeg-static.exe", str(stopped.exception))


if __name__ == "__main__":
    unittest.main()
