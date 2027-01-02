"""Tests for the hand-over script of the direct backend's macOS and Windows checks."""

import json
import tempfile
import unittest
from pathlib import Path

from direct_handover import (
    CRT_STATIC,
    Case,
    Step,
    build_command,
    built_executable,
    ci_llvm,
    corpus_cases,
    corpus_triples,
    matches,
    remove_tree,
    summary,
)


def case(**fields):
    defaults = {"id": "c", "source": Path("c.jai"), "exit_code": 0, "stdout": "", "error": None}
    defaults.update(fields)
    return Case(**defaults)


class DirectHandoverTests(unittest.TestCase):
    def test_a_run_matches_by_exit_code_and_output(self):
        self.assertTrue(matches(case(exit_code=3, stdout="hi\n"), 3, "hi\n", ""))
        self.assertTrue(matches(case(stdout="hi\n"), 0, "hi\r\n", ""), "Windows line ends")
        self.assertFalse(matches(case(exit_code=3), 0, "", ""))
        self.assertFalse(matches(case(stdout="hi\n"), 0, "ho\n", ""))

    def test_an_expected_error_needs_a_failure_naming_it(self):
        expected = case(error="null pointer")
        self.assertTrue(matches(expected, 1, "", "error: null pointer at x"))
        self.assertFalse(matches(expected, 0, "", "null pointer"))
        self.assertFalse(matches(expected, 1, "", "something else"))

    def test_only_cases_with_a_runtime_expectation(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / "tests" / "corpus").mkdir(parents=True)
            manifest = {
                "cases": [
                    {"id": "runs", "source": "runs.jai", "runtime": {"exit_code": 2, "stdout": "x"}},
                    {"id": "fails", "source": "f.jai", "runtime": {"error": "boom"}},
                    {"id": "compile-only", "source": "c.jai"},
                ]
            }
            (root / "tests" / "corpus" / "manifest.json").write_text(json.dumps(manifest), encoding="utf-8")

            cases = corpus_cases(root)

        self.assertEqual([c.id for c in cases], ["runs", "fails"])
        self.assertEqual((cases[0].exit_code, cases[0].stdout, cases[0].error), (2, "x", None))
        self.assertEqual((cases[1].exit_code, cases[1].error), (0, "boom"))

    def test_the_built_executable_is_the_last_artifact_with_one(self):
        messages = "\n".join(
            [
                json.dumps({"reason": "compiler-artifact", "executable": None}),
                "not json",
                json.dumps({"reason": "compiler-artifact", "executable": "/t/debug/jaic"}),
                json.dumps({"reason": "build-finished", "success": True}),
            ]
        )
        self.assertEqual(built_executable(messages), Path("/t/debug/jaic"))
        self.assertIsNone(built_executable(""))

    def test_the_summary_counts_and_shows_why_a_step_failed(self):
        text, ok = summary([Step("macho_links", True), Step("corpus a", False, "exit 1\nstdout ''")])
        self.assertFalse(ok)
        self.assertEqual(
            text.splitlines(),
            ["PASS  macho_links", "FAIL  corpus a", "      exit 1", "      stdout ''", "1 passed, 1 failed"],
        )
        self.assertTrue(summary([Step("a", True)])[1])

    def test_a_mac_runs_its_own_cpu_and_x86_64_under_rosetta(self):
        self.assertEqual(corpus_triples("Darwin", True), ["aarch64-apple-darwin", "x86_64-apple-darwin"])
        self.assertEqual(corpus_triples("Darwin", False), ["x86_64-apple-darwin"])
        self.assertEqual(corpus_triples("Windows", True), ["x86_64-pc-windows-msvc"])
        self.assertEqual(corpus_triples("Linux", False), [])

    def test_windows_builds_jaic_as_ci_does(self):
        self.assertEqual(ci_llvm("Windows"), "static")
        self.assertEqual(ci_llvm("Darwin"), "dynamic")

        command, env = build_command("Windows", False, "static", {"PATH": "p"})
        self.assertIn("--no-default-features", command)
        self.assertEqual(command[command.index("--features") + 1], "static-llvm")
        self.assertEqual(command[command.index("--target") + 1], "x86_64-pc-windows-msvc")
        self.assertEqual(env["CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS"], CRT_STATIC)
        self.assertEqual(env["PATH"], "p")

        _, env = build_command("Windows", True, "static", {"CARGO_TARGET_AARCH64_PC_WINDOWS_MSVC_RUSTFLAGS": "-Dx"})
        self.assertEqual(env["CARGO_TARGET_AARCH64_PC_WINDOWS_MSVC_RUSTFLAGS"], f"-Dx {CRT_STATIC}")

        _, env = build_command("Windows", False, "static", {"RUSTFLAGS": "-Dx"})
        self.assertEqual(env["RUSTFLAGS"], f"-Dx {CRT_STATIC}", "RUSTFLAGS overrides the target's")
        self.assertNotIn("CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS", env)

        _, env = build_command("Windows", False, "static", {"RUSTFLAGS": CRT_STATIC})
        self.assertEqual(env["RUSTFLAGS"], CRT_STATIC, "not added twice")

    def test_a_mac_and_a_dynamic_llvm_keep_the_default_features(self):
        command, env = build_command("Darwin", True, "dynamic", {})
        self.assertNotIn("--no-default-features", command)
        self.assertNotIn("--target", command)
        self.assertEqual(env, {})

        # Windows has no shared LLVM to link, so the static runtime is needed with either feature.
        command, env = build_command("Windows", False, "dynamic", {})
        self.assertIn("--target", command)
        self.assertEqual(env["CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS"], CRT_STATIC)

    def test_a_program_file_still_in_use_is_removed_after_retries_that_are_reported(self):
        calls, waits = [], []

        def rmtree(path):
            calls.append(path)
            if len(calls) < 3:
                raise PermissionError(13, "Access is denied", "x/modify-inferred-value.exe")

        notes = remove_tree(Path("x"), rmtree=rmtree, sleep=waits.append, delays=(0.1, 0.2, 0.5))
        self.assertEqual(len(calls), 3)
        self.assertEqual(waits, [0.1, 0.2])
        self.assertEqual(len(notes), 3)
        self.assertTrue(notes[0].startswith("NOTE: ") and "modify-inferred-value.exe" in notes[0])
        self.assertIn("removed x after 2 retries", notes[-1])

    def test_a_folder_that_stays_in_use_is_left_with_a_warning(self):
        def rmtree(path):
            raise PermissionError(13, "Access is denied", "x/a.exe")

        waits = []
        notes = remove_tree(Path("x"), rmtree=rmtree, sleep=waits.append, delays=(0.1, 0.2))
        self.assertEqual(waits, [0.1, 0.2], "bounded")
        self.assertTrue(notes[-1].startswith("WARNING: left x in place"))

    def test_a_clean_removal_says_nothing(self):
        self.assertEqual(remove_tree(Path("x"), rmtree=lambda p: None, sleep=None), [])

        def gone(path):
            raise FileNotFoundError(path)

        self.assertEqual(remove_tree(Path("x"), rmtree=gone, sleep=None), [])


if __name__ == "__main__":
    unittest.main()
