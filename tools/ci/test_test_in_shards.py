"""Tests for test_in_shards.py's selection of tests."""

import re
import sys
import unittest
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.repo import ROOT

import test_in_shards

WORKFLOW = ROOT / ".github/workflows/sanitizers.yml"


class ShardTests(unittest.TestCase):
    def test_names_are_split_in_order_into_groups_of_at_most_the_size(self):
        self.assertEqual(test_in_shards.shards(["a", "b", "c", "d", "e"], 2), [["a", "b"], ["c", "d"], ["e"]])

    def test_a_size_larger_than_the_list_gives_one_group(self):
        self.assertEqual(test_in_shards.shards(["a", "b"], 10), [["a", "b"]])

    def test_no_names_give_no_groups(self):
        self.assertEqual(test_in_shards.shards([], 3), [])

    def test_the_listing_keeps_tests_and_leaves_out_benchmarks_and_summaries(self):
        output = "m::a: test\nm::b: benchmark\n\n2 tests, 1 benchmarks\nm::c: test\n"

        self.assertEqual(test_in_shards.listed(output), ["m::a", "m::c"])

    def test_the_slices_of_a_run_hold_each_group_once(self):
        groups = [["a"], ["b"], ["c"], ["d"], ["e"]]

        parts = [test_in_shards.sliced(groups, f"{index}/2") for index in (1, 2)]

        self.assertEqual(parts, [[["a"], ["c"], ["e"]], [["b"], ["d"]]])
        self.assertEqual(test_in_shards.sliced(groups, "1/1"), groups)

    def test_a_slice_outside_its_count_is_refused(self):
        for bad in ("0/2", "3/2", "1", "x/2"):
            with self.assertRaises(ValueError, msg=bad):
                test_in_shards.sliced([["a"]], bad)

    def test_the_workflow_runs_every_slice_of_a_split_job(self):
        text = WORKFLOW.read_text(encoding="utf-8")
        legs = re.findall(r"- \{sanitizer: (\w+), part: ([\w-]+)(?:, slice: (\d+/\d+))?\}", text)
        slices = {}

        for sanitizer, part, piece in legs:
            slices.setdefault((sanitizer, part), []).append(piece or "1/1")

        self.assertEqual(slices, {
            ("address", "compiler"): ["1/1"], ("address", "language-server"): ["1/1"], ("address", "native"): ["1/1"],
            ("thread", "compiler"): ["1/1"], ("thread", "language-server"): ["1/2", "2/2"],
        })
        self.assertIn("--slice ${{ matrix.slice || '1/1' }}", text)

    def test_the_other_targets_leave_out_the_large_one(self):
        metadata = {
            "packages": [
                {
                    "name": "p",
                    "targets": [
                        {"name": "p", "kind": ["lib"]},
                        {"name": "integration", "kind": ["test"]},
                        {"name": "scale", "kind": ["test"]},
                        {"name": "tool", "kind": ["bin"]},
                    ],
                },
                {"name": "q", "targets": [{"name": "other", "kind": ["test"]}]},
            ]
        }

        self.assertEqual(test_in_shards.other_test_targets(metadata, "p", "integration"), ["scale"])
        self.assertTrue(test_in_shards.has_library(metadata, "p"))
        self.assertFalse(test_in_shards.has_library(metadata, "q"))


if __name__ == "__main__":
    unittest.main()
