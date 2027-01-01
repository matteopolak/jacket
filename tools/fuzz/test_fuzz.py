# Ours: the fuzz runner's listing and the coverage list that names what each area is fuzzed by.
import argparse
import json
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import check_targets as ct
import fuzz
import seed_corpus


class Matrix(unittest.TestCase):
    def test_a_target_kept_out_of_the_nightly_job_is_still_a_target(self):
        targets = {"a": {}, "b": {"not_nightly": "its tests fail"}}
        with mock.patch.object(fuzz, "compiler_targets", return_value=targets), mock.patch("builtins.print") as printed:
            fuzz.command_matrix(argparse.Namespace(kind="compiler"))
            self.assertEqual(json.loads(printed.call_args.args[0]), {"target": ["a"]})
            self.assertEqual(fuzz.kind_of("b"), "compiler")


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


class SessionSeeds(unittest.TestCase):
    def test_messages_open_programs_without_the_library_and_saved_inputs_stay_as_they_are(self):
        with tempfile.TemporaryDirectory() as folder:
            count = seed_corpus.session_seeds(Path(folder))
            seeds = {path.read_bytes() for path in Path(folder).iterdir()}
        saved = {path.read_bytes() for path in (seed_corpus.FUZZ / "regressions" / "lsp_json").iterdir()}
        self.assertGreater(count, 100)
        self.assertLessEqual(saved, seeds)
        for data in seeds - saved:
            opened = json.loads(data.split(b"\n")[0])
            self.assertEqual(opened["method"], "textDocument/didOpen")
            self.assertNotIn("#import", opened["params"]["textDocument"]["text"])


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


class InputTimeout(unittest.TestCase):
    """Only the coverage replay gives an input longer than the target's own limit."""

    def flag(self, *arguments: str) -> str:
        with tempfile.TemporaryDirectory() as folder, mock.patch.object(fuzz, "FUZZ", Path(folder)), \
                mock.patch.object(fuzz.seed_corpus, "seed"), mock.patch.object(fuzz.seed_corpus, "trim_corpus"), \
                mock.patch.object(fuzz, "cargo_fuzz", return_value=0) as cargo_fuzz, \
                mock.patch.object(fuzz.shutil, "which", return_value="cargo"), mock.patch("sys.argv", ["fuzz.py", *arguments]):
            fuzz.main()
        return next(a for a in cargo_fuzz.call_args.args[0] if a.startswith("-timeout="))

    def test_fuzzing_keeps_each_targets_own_limit(self):
        for target in ("interp", "check", "generated", "metaprogram"):
            self.assertEqual(self.flag("run", target), "-timeout=10", target)

    def test_the_coverage_replay_gives_a_slower_build_more_time(self):
        self.assertEqual(self.flag("coverage", "interp"), "-timeout=30")
        self.assertEqual(self.flag("coverage", "lsp_typing"), "-timeout=120")


if __name__ == "__main__":
    unittest.main()
