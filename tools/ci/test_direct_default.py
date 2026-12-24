"""The report of tools/ci/direct_default.py: declined functions, refused builds and failed tests."""

import io
import sys
import unittest
from pathlib import Path
from unittest.mock import patch

from ci import direct_default

RUN = """\
    Starting 3 tests across 1 binary
        FAIL [   0.652s] ( 1/3) jaic-cli::integration avr::code_pointers
  stderr ───
    error: writing prog.elf: direct does not support optimized builds (`-o`, `-od`, `-O1` and above)
        FAIL [   0.400s] ( 2/3) jaic-cli::native fibers::on_i686
  stderr ───
    error[cli-failure]: direct does not support the X86 Linux target (only x86-64 and arm64 have a lowering so far)
    error[cli-failure]: direct does not support the X86 Linux target (only x86-64 and arm64 have a lowering so far)
        FAIL [   0.300s] ( 3/3) jaic-cli::native asm::two
  stderr ───
    error: direct does not support SYSCALL_SYSRET, in 'write_one' (2 functions declined in all)
────────────
     Summary [   1.400s] 3 tests run: 0 passed, 3 failed, 0 skipped
"""


class RunTests(unittest.TestCase):
    def test_a_run_echoes_text_the_console_codec_cannot_encode(self):
        raw = io.BytesIO()
        console = io.TextIOWrapper(raw, encoding="cp1252", write_through=True)
        command = [sys.executable, "-c", "import sys; sys.stdout.buffer.write('\u2500\u2500 ok\\n'.encode())"]

        with patch.object(sys, "stdout", console):
            passed, out = direct_default.run(command, {}, Path.cwd())

        self.assertTrue(passed)
        self.assertIn("\u2500\u2500 ok", out)
        self.assertIn("\u2500\u2500 ok".encode(), raw.getvalue())


class ReportTests(unittest.TestCase):
    def test_a_missing_system_library_is_named_by_each_linker(self):
        for message in (
            "ld: cannot find -lSDL2",
            "ld: library not found for -lSDL2",
            "ld: library 'SDL2' not found",
            "LINK : fatal error LNK1181: cannot open input file 'sdl2.lib'",
            "lld-link: error: could not open 'sdl2.lib': no such file or directory",
        ):
            self.assertTrue(direct_default.missing_library(message), message)
        self.assertFalse(direct_default.missing_library("error: unresolved external symbol main"))

    def test_declined_functions_are_counted_apart_from_refused_builds(self):
        self.assertEqual(direct_default.declines(RUN), [("SYSCALL_SYSRET", "write_one", 2)])

    def test_the_failed_tests_follow_the_summary(self):
        self.assertEqual(
            direct_default.failed_tests(RUN),
            [
                "0 of 3 tests passed",
                "failed: `jaic-cli::integration avr::code_pointers`",
                "failed: `jaic-cli::native fibers::on_i686`",
                "failed: `jaic-cli::native asm::two`",
            ],
        )

    def test_a_test_that_timed_out_or_crashed_is_named_too(self):
        out = (
            "     TIMEOUT [ 600.001s] (1/3) jaic-cli::integration cache::slow\n"
            "     SIGSEGV [   0.200s] (2/3) jaic-cli::native asm::crashes\n"
            "       ABORT [   0.200s] (3/3) jaic-cli::native asm::aborts\n"
            "     Summary [ 600.500s] 3 tests run: 0 passed, 2 failed, 1 timed out, 0 skipped\n"
        )

        self.assertEqual(
            direct_default.failed_tests(out),
            [
                "0 of 3 tests passed",
                "failed: `jaic-cli::integration cache::slow`",
                "failed: `jaic-cli::native asm::crashes`",
                "failed: `jaic-cli::native asm::aborts`",
            ],
        )

    def test_the_suite_leaves_out_only_tests_that_run_no_backend(self):
        library = "test(=every_stdlib_module_checks_for_every_target)"
        linux, env = direct_default.native_tests("linux-x64")
        self.assertIn(library, linux)
        self.assertNotIn("JACKET_STDLIB_TARGETS_OS", env)

        # Only a Windows host can run what compile-time code calls of Windows.
        windows, env = direct_default.native_tests("windows-arm64")
        self.assertNotIn(library, windows)
        self.assertEqual(env["JACKET_STDLIB_TARGETS_OS"], "windows")

        for filtered in (linux, windows):
            self.assertIn("every_program_sends_the_same_messages_from_a_cache", filtered)
            self.assertIn("every_example_program_checks_on_", filtered)
            self.assertNotIn("every_program_builds", filtered)


if __name__ == "__main__":
    unittest.main()
