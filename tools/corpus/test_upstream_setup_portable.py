"""The `setup` steps of the sweep cases must mean the same on every host that runs them."""

import re
import unittest

from corpus import upstream_manifest


class PortableSetup(unittest.TestCase):
    def test_no_step_runs_sed(self):
        # GNU and BSD sed read `-i` differently, and Git for Windows' cannot start in the sandbox:
        # a text change is an `edit` or `append` step (corpus/setup_edits.py).
        wrong = [
            case["id"]
            for case in upstream_manifest.cases()
            for command in case.get("setup", [])
            if isinstance(command, list) and any(re.search(r"(^|[\s;&|])sed\s", f"{part} ") for part in command)
        ]
        self.assertEqual(wrong, [])

    def test_cases_run_on_windows_start_no_program(self):
        wrong = [
            case["id"]
            for case in upstream_manifest.cases()
            if "windows-x64" in case.get("only", [])
            and not all(isinstance(step, dict) for step in case.get("setup", []))
        ]
        self.assertEqual(wrong, [])


if __name__ == "__main__":
    unittest.main()
