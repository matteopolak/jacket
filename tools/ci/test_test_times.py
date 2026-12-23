import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import test_times

XML = """<?xml version="1.0"?><testsuites><testsuite name="m">
<testcase name="a" time="1.5"/><testcase name="b&lt;c&gt;" time="0.25"/><testcase name="s" time="9"><skipped/></testcase>
</testsuite></testsuites>"""
OTHER = """<?xml version="1.0"?><testsuites><testsuite name="m"><testcase name="a" time="4"/></testsuite></testsuites>"""


def leg(root, artifact, text, mode="native"):
    folder = Path(root, artifact)
    folder.mkdir(parents=True, exist_ok=True)
    (folder / (mode + ".xml")).write_text(text, encoding="utf-8")


class TestTimes(unittest.TestCase):
    def test_times_add_up_across_files_and_skips_are_left_out(self):
        with tempfile.TemporaryDirectory() as tmp:
            for mode in ("native", "interp"):
                Path(tmp, mode + ".xml").write_text(XML, encoding="utf-8")
            totals = test_times.totals(sorted(Path(tmp).glob("*.xml")))
        self.assertEqual(totals, {"a": 3.0, "b<c>": 0.5})

    def test_files_are_picked_by_the_artifact_they_came_from(self):
        with tempfile.TemporaryDirectory() as tmp:
            leg(tmp, "jacket-test-times-linux-x64-1", XML)
            leg(tmp, "jacket-test-times-windows-x64-1", OTHER)
            windows = test_times.totals(test_times.collect([tmp], only="jacket-test-times-windows-*"))
            rest = test_times.totals(test_times.collect([tmp], skip="jacket-test-times-windows-*"))
        self.assertEqual(windows, {"a": 4.0})
        self.assertEqual(rest, {"a": 1.5, "b<c>": 0.25})

    def test_a_run_that_lost_legs_still_gives_a_whole_table(self):
        # Only one leg finished, and another left a file cut off in the middle.
        with tempfile.TemporaryDirectory() as tmp:
            leg(tmp, "jacket-test-times-linux-x64-1", OTHER)
            leg(tmp, "jacket-test-times-linux-x64-2", XML[:60])
            Path(tmp, "base.json").write_text(json.dumps({"a": 1.0, "kept": 7.0}), encoding="utf-8")
            out = subprocess.run(
                [sys.executable, test_times.__file__, tmp, "--base", str(Path(tmp, "base.json"))],
                capture_output=True, text=True, check=True, encoding="utf-8",
            )
        # `a` is the new measurement, and what the lost legs would have measured keeps its old time.
        self.assertEqual(json.loads(out.stdout), {"a": 4.0, "kept": 7.0})
        self.assertIn("skipping", out.stderr)

    def test_with_no_files_the_base_table_is_the_result(self):
        self.assertEqual(test_times.merge({"b": 2.0, "a": 1.0}, {}), {"a": 1.0, "b": 2.0})


if __name__ == "__main__":
    unittest.main()
