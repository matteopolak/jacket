import tempfile
import unittest
from unittest import mock
from pathlib import Path

import run
from toolkit.repo import exe_name

TWO_SUITES = """CONFORMANCE SUITE PASSED: 5786 successes, 4 skipped, 0 expected failures, 0 unexpected failures.
CONFORMANCE SUITE PASSED: 909 successes, 0 skipped, 0 expected failures, 0 unexpected failures.
"""


class Output(unittest.TestCase):
    def test_every_suite_summary_is_found(self):
        rows = run.SUMMARY.findall(TWO_SUITES)
        self.assertEqual([row[1:] for row in rows], [("5786", "4", "0", "0"), ("909", "0", "0", "0")])

    def test_a_failed_suite_is_found_too(self):
        rows = run.SUMMARY.findall("CONFORMANCE SUITE FAILED: 10 successes, 0 skipped, 1 expected failures, 2 unexpected failures.")
        self.assertEqual(rows[0][0], "FAILED")


class Generator(unittest.TestCase):
    def test_windows_builds_with_nmake_since_ninja_cannot_open_a_pipe_in_an_app_container(self):
        self.assertEqual(run.cmake_generator("nt"), ("NMake Makefiles", "nmake"))

    def test_other_systems_build_with_ninja(self):
        self.assertEqual(run.cmake_generator("posix"), ("Ninja", "ninja"))


class Tools(unittest.TestCase):
    def test_the_build_tools_are_looked_for_on_the_path_the_build_gets(self):
        with tempfile.TemporaryDirectory() as folder:
            for name in ("cmake", "nmake", "cl"):
                # Windows finds only names with an executable extension.
                (Path(folder) / exe_name(name)).write_text("", encoding="utf-8")
                (Path(folder) / exe_name(name)).chmod(0o755)
            self.assertIsNone(run.missing_tool("nt", folder))
            (Path(folder) / exe_name("nmake")).unlink()
            self.assertEqual(run.missing_tool("nt", folder), "nmake")


class Hosts(unittest.TestCase):
    def test_windows_is_refused_before_anything_is_fetched(self):
        with mock.patch.object(run.sys, "platform", "win32"), mock.patch.object(run.sys, "argv", ["run.py"]), \
                mock.patch.object(run, "fetch_sources", side_effect=AssertionError("fetched")):
            with self.assertRaisesRegex(SystemExit, "macOS or Linux"):
                run.main()


if __name__ == "__main__":
    unittest.main()
