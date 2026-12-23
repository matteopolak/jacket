"""Selection/accounting controls; no synthetic bytes count as OS execution."""

import unittest
import json
import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import Mock, patch

from check_platform_io import CONTRACTS, main, run_wasm_contract, wasm_skip_reason
from toolkit.repo import ROOT

SOURCES = {name: ROOT / "stdlib" / f"{name}.jai" for name in CONTRACTS}


def jacket_events(source, event, reason=None):
    """What `jacket test --format json` prints for one test."""
    lines = [
        {"type": "run", "event": "started", "tests": 1},
        {"type": "test", "event": "started", "name": source.stem},
        {"type": "test", "event": event, "file": str(source), "reason": reason},
    ]
    return subprocess.CompletedProcess([], 0, "".join(json.dumps(line) + "\n" for line in lines), "")


class PlatformCapabilityTests(unittest.TestCase):
    def test_full_runner_preserves_native_and_cross_checks(self):
        with TemporaryDirectory() as temporary:
            arguments = [
                "check_platform_io.py",
                "--jaic",
                str(Path(__file__).resolve()),
                "--compiler-build-root",
                str(ROOT / "tools"),
                "--stdlib",
                str(ROOT / "stdlib"),
                "--output-dir",
                temporary,
                "--native",
                "--cross-check",
                "--wasm",
                "--case",
                "Process/tests/lifecycle",
                "--case",
                "Thread/tests/synchronization",
            ]
            rejection = subprocess.CompletedProcess(
                [], 1, b"", b"conflicts with the configured runtime instance"
            )
            with (
                patch("sys.argv", arguments),
                patch("check_platform_io.os.name", "posix"),
                patch("check_platform_io.run") as run,
                patch("check_platform_io.subprocess.run", return_value=rejection),
                patch("check_platform_io.jacket_binary", return_value=Path("jacket")),
                patch("check_platform_io.wasm_skip_reason", return_value="skipped on wasm: no threads"),
            ):
                main()
            commands = [list(map(str, call.args[0])) for call in run.call_args_list]
            for stem in ("lifecycle", "synchronization"):
                selected = [
                    command
                    for command in commands
                    if len(command) > 1 and command[1].endswith(stem + ".jai")
                ]
                self.assertEqual(
                    len(selected), 8
                )  # four desktop checks, two interpreter, two native builds
                self.assertEqual(sum("-interp" in command for command in selected), 2)
                self.assertEqual(sum("-exe" in command for command in selected), 2)
                self.assertFalse(any("wasm" in command for command in selected))
            rows = json.loads((Path(temporary) / "wasm-results.json").read_text(encoding="utf-8"))[
                "results"
            ]
            self.assertEqual(len(rows), 8)
            self.assertTrue(all(row["passed"] is None for row in rows))

    def test_every_contract_has_a_source(self):
        for name, path in SOURCES.items():
            self.assertTrue(path.is_file(), name)

    def test_the_skip_is_what_jacket_test_says(self):
        source = SOURCES["File/tests/unicode-paths"]
        for event, reason, expected in [
            ("skipped", "skipped on wasm: from the module", "skipped on wasm: from the module"),
            ("passed", None, None),
            ("failed", None, None),
        ]:
            with self.subTest(event=event), patch("check_platform_io.toolkit_run") as run:
                run.return_value = jacket_events(source, event, reason)
                self.assertEqual(wasm_skip_reason(Path("jacket"), source, {}), expected)
                command = run.call_args.args[0]
                self.assertIn("--check-only", command)
                self.assertEqual(run.call_args.kwargs["cwd"], source.parent.parent)

    def test_a_test_jacket_does_not_report_is_an_error(self):
        source = SOURCES["File/tests/unicode-paths"]
        with patch("check_platform_io.toolkit_run") as run:
            run.return_value = subprocess.CompletedProcess([], 1, "", "error: no tests match")
            with self.assertRaisesRegex(RuntimeError, "no tests match"):
                wasm_skip_reason(Path("jacket"), source, {})

    def test_skipped_contracts_do_not_invoke_wasm_or_count_passed(self):
        attempt = Mock()
        source = SOURCES["Thread/tests/synchronization"]
        rows = run_wasm_contract("jaic", source, Path("out"), {}, attempt, "no threads")
        attempt.assert_not_called()
        self.assertEqual(
            [r["mode"] for r in rows],
            ["wasm-check", "wasm-interp", "wasm-native-O0", "wasm-native-O2"],
        )
        self.assertTrue(
            all(
                r["status"] == "platform_unavailable" and r["passed"] is None and r["reason"] == "no threads"
                for r in rows
            )
        )

    def test_supported_wasm_fixtures_retain_all_modes(self):
        for name in CONTRACTS:
            attempt = Mock(return_value=True)
            rows = run_wasm_contract("jaic", SOURCES[name], Path("out"), {}, attempt, None)
            self.assertEqual(attempt.call_count, 6)
            self.assertTrue(
                all(r["status"] == "passed" and r["passed"] is True for r in rows)
            )
            self.assertIn("-no_dce", attempt.call_args_list[0].args[0])
            self.assertIn("-interp", attempt.call_args_list[1].args[0])
            self.assertEqual(
                [attempt.call_args_list[i].args[0][0] for i in (3, 5)], ["node", "node"]
            )

    def test_real_build_or_execution_failure_remains_failure(self):
        attempt = Mock(side_effect=[True, False, False, True, False])
        rows = run_wasm_contract(
            "jaic", SOURCES[CONTRACTS[0]], Path("out"), {}, attempt, None
        )
        self.assertEqual([r["passed"] for r in rows], [True, False, False, False])
        self.assertEqual(attempt.call_count, 5)
        self.assertTrue(all(r["status"] == "failed" for r in rows[1:]))


if __name__ == "__main__":
    unittest.main()
