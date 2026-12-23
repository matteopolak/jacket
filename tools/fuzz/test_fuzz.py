# Ours: the fuzz runner's listing and the coverage list that names what each area is fuzzed by.
import argparse
import tempfile
import unittest
from pathlib import Path

import check_targets as ct
import fuzz
import seed_corpus


class CoverageList(unittest.TestCase):
    def test_the_checked_in_coverage_list_is_complete(self):
        self.assertEqual(ct.coverage_problems(fuzz.coverage_manifest(), fuzz.compiler_targets(), ct.workspace_crates()), [])

    def test_a_crate_with_no_entry_is_reported(self):
        manifest = {"sessions": {}, "areas": {"a": {"exempt": "tests only"}}}
        self.assertEqual(
            ct.coverage_problems(manifest, {}, ["a", "b"]), ["crate b: has no entry in fuzz/coverage.json"]
        )

    def test_an_exemption_needs_a_reason(self):
        manifest = {"sessions": {}, "areas": {"a": {"exempt": " "}}}
        self.assertEqual(ct.coverage_problems(manifest, {}, ["a"]), ["a: exempt needs a reason"])

    def test_a_named_target_must_exist_and_every_target_must_be_covered(self):
        manifest = {"sessions": {}, "areas": {"a": {"targets": ["lexer", "gone"]}}}
        found = ct.coverage_problems(manifest, {"lexer": {}, "orphan": {}}, ["a"])
        self.assertEqual(found, ["a: names the unknown target gone", "orphan: no area of fuzz/coverage.json lists it"])


class Listing(unittest.TestCase):
    def test_every_kind_is_listed_and_each_target_has_one_kind(self):
        rows = fuzz.listing(None)
        self.assertEqual({r["kind"] for r in rows}, {"compiler", "session", "stdlib"})
        names = [r["target"] for r in rows]
        self.assertEqual(len(names), len(set(names)))
        for row in rows:
            self.assertEqual(fuzz.kind_of(row["target"]), row["kind"])


class Build(unittest.TestCase):
    def test_a_build_and_a_run_pass_cargo_fuzz_the_same_flags(self):
        """A separate build step must produce the binary the run step uses, or the run builds again."""
        flags = fuzz.fuzz_flags("address")
        self.assertEqual(flags[:3], ["--sanitizer", "address", "--debug-assertions"])
        self.assertEqual(flags[3], "--target")
        self.assertEqual(fuzz.build_command("check", "address"), ["build", *flags, "check"])


class Shard(unittest.TestCase):
    NAMES = [f"input-{index}" for index in range(100)]

    def kept(self, shard):
        with tempfile.TemporaryDirectory() as folder:
            for name in self.NAMES:
                Path(folder, name).write_text(name, encoding="utf-8")
            seed_corpus.shard_corpus(Path(folder), shard)
            return sorted(path.name for path in Path(folder).iterdir())

    def test_the_shards_share_out_every_file_once(self):
        parts = [self.kept((index, 4)) for index in range(1, 5)]
        self.assertEqual(sorted(sum(parts, [])), sorted(self.NAMES))
        self.assertTrue(all(10 < len(part) < 40 for part in parts), [len(part) for part in parts])

    def test_a_file_stays_in_its_shard_whatever_else_the_corpus_holds(self):
        before = self.kept((2, 4))
        self.NAMES = self.NAMES[::2]
        self.assertEqual(self.kept((2, 4)), sorted(set(before) & set(self.NAMES)))

    def test_a_shard_is_written_as_k_of_n(self):
        self.assertEqual(fuzz.shard_of("2/6"), (2, 6))
        for wrong in ("0/6", "7/6", "6", "a/b"):
            with self.assertRaises(argparse.ArgumentTypeError, msg=wrong):
                fuzz.shard_of(wrong)


if __name__ == "__main__":
    unittest.main()
