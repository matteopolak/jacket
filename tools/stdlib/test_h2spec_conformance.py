import tempfile
import unittest
from pathlib import Path
from unittest import mock

import h2spec_conformance

REPORT = """<?xml version="1.0"?>
<testsuites>
  <testsuite name="5.1. Stream States" package="http2/5.1" id="5.1" tests="3">
    <testcase package="http2/5.1" classname="idle: Sends a DATA frame" time="0.0001"></testcase>
    <testcase package="http2/5.1" classname="closed: Sends a DATA frame" time="3.0">
      <error>Timeout</error>
    </testcase>
    <testcase package="http2/5.1" classname="skipped one"><skipped></skipped></testcase>
  </testsuite>
</testsuites>
"""


class Report(unittest.TestCase):
    def test_a_case_is_named_by_its_section_and_description(self):
        with tempfile.TemporaryDirectory() as folder:
            report = Path(folder) / "report.xml"
            report.write_text(REPORT, encoding="utf-8")
            failed, passed, skipped = h2spec_conformance.results(report)
        self.assertEqual(failed, ["http2/5.1 closed: Sends a DATA frame"])
        self.assertEqual(passed, ["http2/5.1 idle: Sends a DATA frame"])
        self.assertEqual(skipped, 1)


class Expected(unittest.TestCase):
    def test_comments_and_blank_lines_are_skipped(self):
        with tempfile.TemporaryDirectory() as folder:
            listed = Path(folder) / "expected.txt"
            listed.write_text("# why\n\nhttp2/1 a\nhttp2/2 b\n", encoding="utf-8")
            with mock.patch.object(h2spec_conformance, "EXPECTED", listed):
                self.assertEqual(h2spec_conformance.expected_failures(), {"http2/1 a", "http2/2 b"})


if __name__ == "__main__":
    unittest.main()
