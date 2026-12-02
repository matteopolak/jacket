import unittest

import sweep_summary


class SummaryTests(unittest.TestCase):
    def test_counts_by_label_and_mode_and_lists_failures(self):
        rows = {
            "interpreted": [
                {"id": "a", "mode": "run", "outcome": "pass", "detail": ""},
                {"id": "b", "mode": "run", "outcome": "fail", "detail": "exit 1"},
                {"id": "c", "mode": "check", "outcome": "pass", "detail": ""},
            ]
        }
        text, ok = sweep_summary.summarize(rows)
        self.assertFalse(ok)
        self.assertIn("| interpreted | run | 1 | 1 | 0 | 0 | 0 | 0 |", text)
        self.assertIn("| interpreted | check | 1 | 0 | 0 | 0 | 0 | 0 |", text)
        self.assertIn("- `b` (interpreted): exit 1", text)

    def test_all_passing_is_ok(self):
        text, ok = sweep_summary.summarize({"native": [{"id": "a", "mode": "run", "outcome": "pass", "detail": ""}]})
        self.assertTrue(ok)
        self.assertNotIn("Failures", text)


if __name__ == "__main__":
    unittest.main()
