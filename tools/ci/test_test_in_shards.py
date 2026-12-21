"""Tests for test_in_shards.py's selection of tests."""

import unittest

import test_in_shards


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
