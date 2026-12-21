"""Runner policy tests only; SDK/compiler/native execution is deliberately absent."""

from pathlib import Path
import tempfile
import os
import re
import subprocess
import sys
import unittest

from toolkit.repo import ROOT

SCRATCH = (
    os.environ.get("RUNNER_TEMP") or os.environ.get("TMPDIR") or tempfile.gettempdir()
)


class RunnerContracts(unittest.TestCase):
    def test_windows_jobs_stop_checks_when_the_build_fails(self):
        workflow = (ROOT / ".github/workflows/ci.yml").read_text(encoding="utf-8")
        for job, next_job in (
            ("windows-native", "windows-stdlib"),
            ("windows-stdlib", "windows-smoke"),
        ):
            text = workflow.split("\n  " + job + ":\n", 1)[1].split(
                "\n  " + next_job + ":\n", 1
            )[0]
            self.assertIn("        id: build\n", text)
            for line in text.splitlines():
                if "!cancelled()" in line:
                    self.assertIn("steps.build.outcome == 'success'", line)

    def test_wgpu_native_is_fetched_only_by_the_native_libs_cache_action(self):
        # Every job that runs WebGPU or UI tests gets it from the action; a job's own fetch would drift from it.
        action = (ROOT / ".github/actions/native-libs-cache/action.yml").read_text(encoding="utf-8")
        self.assertIn("tools/bindings/fetch_wgpu_native.py", action)
        for workflow in sorted((ROOT / ".github/workflows").glob("*.yml")):
            with self.subTest(workflow=workflow.name):
                self.assertNotIn("fetch_wgpu_native", workflow.read_text(encoding="utf-8"))

    def test_workflows_that_run_rust_tests_have_no_check_time_limit(self):
        # The language server's and linter's checks stop after 10 s of wall clock by default;
        # instrumented or shared runners pass that on a sound program, so every workflow whose
        # Rust tests check programs turns the limit off, as ci.yml does.
        runs_tests = re.compile(r"cargo (?:\S+ )*(?:test|nextest|llvm-cov|mutants)\b")
        for workflow in sorted((ROOT / ".github/workflows").glob("*.yml")):
            text = workflow.read_text(encoding="utf-8")
            if not runs_tests.search(text):
                continue
            head = text.split("\njobs:\n", 1)[0]
            with self.subTest(workflow=workflow.name):
                self.assertIn("\n  JACKET_CHECK_TIME_LIMIT: '0'\n", head)

    def test_native_provider_refuses_existing_output_without_building_or_deleting(self):
        with tempfile.TemporaryDirectory(dir=SCRATCH) as directory:
            marker = Path(directory) / "preserved-receipt"
            marker.write_text("prior result", encoding="utf-8")
            result = subprocess.run(
                [
                    sys.executable,
                    str(ROOT / "tools/native_libs/build_ci_native_bindings.py"),
                    "--output",
                    directory,
                ],
                capture_output=True,
                text=True,
                timeout=5, encoding="utf-8",
            )
            self.assertEqual(result.returncode, 2)
            self.assertIn("must be fresh", result.stderr)
            self.assertEqual(marker.read_text(encoding="utf-8"), "prior result")

    def test_ci_builds_only_the_verified_profile_cohort_with_real_callbacks(self):
        from native_libs import build_ci_native_bindings

        libraries, profiles, abi = build_ci_native_bindings.selected_libraries()
        self.assertEqual(abi, 8)
        self.assertEqual(len(profiles), 23)
        for profile in profiles:
            self.assertIn(profile["sdk"], libraries)
            self.assertIn(profile["callbacks"], libraries)
        self.assertEqual(len(profiles), len(build_ci_native_bindings.PROFILES))


if __name__ == "__main__":
    unittest.main()
