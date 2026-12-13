"""Tests for run_miri.py's skip-list check."""

import unittest

import run_miri


class SkipListTests(unittest.TestCase):
    TESTS = {"jaic": ["interp::fibers::tests::switches", "records::tests::layout"]}

    def test_an_entry_with_a_reason_that_matches_a_test_passes(self):
        self.assertEqual(run_miri.problems({"jaic": {"interp::fibers::": "switches stacks"}}, self.TESTS), [])

    def test_an_entry_without_a_reason_is_reported(self):
        self.assertEqual(
            run_miri.problems({"jaic": {"records::": " "}}, self.TESTS),
            ["jaic: records::: no reason"],
        )

    def test_an_entry_that_matches_no_test_is_reported(self):
        self.assertEqual(
            run_miri.problems({"jaic": {"interp::gone::": "calls foreign code"}}, self.TESTS),
            ["jaic: interp::gone::: matches no test"],
        )

    def test_a_crate_that_is_not_run_is_reported(self):
        self.assertEqual(run_miri.problems({"jaic-cli": {"x": "y"}}, self.TESTS), ["jaic-cli: not in CRATES"])

    def test_skipped_names_become_one_nextest_filter(self):
        self.assertEqual(
            run_miri.filterset({"interp::fibers::": "switches stacks", "records::tests::layout": "slow"}),
            "not (test(interp::fibers::) | test(records::tests::layout))",
        )

    def test_a_crate_with_nothing_skipped_runs_every_test(self):
        self.assertEqual(run_miri.filterset({}), "all()")

    def test_the_real_list_gives_every_entry_a_reason(self):
        for crate, entries in run_miri.SKIP.items():
            self.assertIn(crate, run_miri.CRATES)
            for name, reason in entries.items():
                self.assertTrue(reason.strip(), f"{crate}: {name}")


if __name__ == "__main__":
    unittest.main()
