# Ours: the fuzz runner's listing and the coverage list that names what each area is fuzzed by.
import unittest

import check_targets as ct
import fuzz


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


if __name__ == "__main__":
    unittest.main()
