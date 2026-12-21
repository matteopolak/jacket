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

    def test_a_refused_build_counts_once_per_test_by_reason(self):
        self.assertEqual(
            dict(direct_default.refusals(RUN)),
            {
                "optimized builds (`-o`, `-od`, `-O1` and above)": 1,
                "the X86 Linux target (only x86-64 and arm64 have a lowering so far)": 1,
            },
        )

    def test_a_reason_printed_as_a_debug_string_counts_with_the_plain_one(self):
        run = (
            "        FAIL [   0.1s] ( 1/2) jaic-cli::native a::one\n"
            "    error: direct does not support optimized builds (`-o`)\n"
            "        FAIL [   0.1s] ( 2/2) jaic-cli::native a::two\n"
            '    Output { stderr: "error: direct does not support optimized builds (`-o`)\\n" }\n'
        )
        self.assertEqual(dict(direct_default.refusals(run)), {"optimized builds (`-o`)": 2})

    def test_a_run_whose_failures_are_all_refused_builds_is_tallied_not_failed(self):
        refused_only = RUN.split("        FAIL [   0.300s]")[0]
        self.assertTrue(direct_default.only_refusals(refused_only))
        # A declined function is a failure of its own.
        self.assertFalse(direct_default.only_refusals(RUN))
        self.assertFalse(direct_default.only_refusals("     Summary [   1.0s] 3 tests run: 3 passed, 0 skipped\n"))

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


if __name__ == "__main__":
    unittest.main()
