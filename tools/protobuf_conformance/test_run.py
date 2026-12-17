import unittest

import run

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


if __name__ == "__main__":
    unittest.main()
