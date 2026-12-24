import tempfile
import unittest
from pathlib import Path
from unittest import mock

from bench import gate


class Parsing(unittest.TestCase):
    def test_allocation_totals_come_from_the_total_line(self):
        stderr = "jaic-alloc: front end 5 10\njaic-alloc: total 7 99\n"
        self.assertEqual(gate.parse_allocations(stderr), (7, 99))
        self.assertIsNone(gate.parse_allocations("nothing"))

    def test_cachegrind_summary(self):
        self.assertEqual(gate.parse_instructions("==1== I   refs:      1,234,567\n"), 1234567)


class Comparison(unittest.TestCase):
    def test_growth_past_the_threshold_regresses(self):
        regressions, improvements, _ = gate.compare({"w": {"alloc_blocks": 1000}}, {"w": {"alloc_blocks": 1030}})
        self.assertEqual(len(regressions), 1)
        self.assertEqual(improvements, [])

    def test_growth_within_the_threshold_passes(self):
        self.assertEqual(gate.compare({"w": {"alloc_blocks": 1000}}, {"w": {"alloc_blocks": 1010}})[0], [])

    def test_a_large_improvement_is_reported_not_failed(self):
        regressions, improvements, _ = gate.compare({"w": {"instructions": 1000}}, {"w": {"instructions": 900}})
        self.assertEqual(regressions, [])
        self.assertEqual(len(improvements), 1)

    def test_missing_entries_on_either_side_fail(self):
        self.assertEqual(len(gate.compare({}, {"w": {"alloc_bytes": 1}})[0]), 1)
        self.assertEqual(len(gate.compare({"gone": {"alloc_bytes": 1}}, {})[0]), 1)

    def test_scaling_the_threshold(self):
        self.assertEqual(gate.compare({"w": {"alloc_blocks": 1000}}, {"w": {"alloc_blocks": 1030}}, 2.0)[0], [])


class Summary(unittest.TestCase):
    def test_the_failing_rows_come_before_the_table(self):
        text = gate.summary("Gate", ["w alloc_blocks: 1 -> 2"], "| table |")
        self.assertLess(text.index("w alloc_blocks: 1 -> 2"), text.index("| table |"))
        self.assertIn("1 failing", text)

    def test_a_pass_has_only_the_table(self):
        self.assertNotIn("failing", gate.summary("Gate", [], "| table |"))


class Instructions(unittest.TestCase):
    def test_a_missing_valgrind_fails_unless_instructions_are_skipped(self):
        with mock.patch.object(gate.shutil, "which", return_value=None):
            with self.assertRaises(SystemExit) as stopped:
                gate.wants_instructions(False)
            self.assertIn("apt install valgrind", str(stopped.exception))
            self.assertFalse(gate.wants_instructions(True))

    def test_an_installed_valgrind_counts_instructions(self):
        with mock.patch.object(gate.shutil, "which", return_value="/usr/bin/valgrind"):
            self.assertTrue(gate.wants_instructions(False))


class CorpusWorkloadsTest(unittest.TestCase):
    def test_a_missing_project_fails_its_own_workload_with_the_fetch_command(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / "corpus/o--here").mkdir(parents=True)
            entries = [{"path": "o--gone/main.jai"}, {"path": "o--here/main.jai"}]
            with mock.patch.object(gate, "CORPUS", root / "corpus"), \
                 mock.patch.object(gate.Sandbox, "available", return_value=None):
                gone, here = gate.corpus_workloads(root / "scratch", entries)
            self.assertEqual((gone[0], here[0]), ("o--gone/check", "o--here/check"))
            self.assertTrue(here[1].is_dir())
            with self.assertRaisesRegex(gate.Failed, r"o--gone.*gate\.py --fetch"):
                gate.measure(root / "jaic", root / "scratch", gone, False)

    def test_every_listed_project_is_fetched_once(self):
        entries = [{"path": "a--b/x.jai"}, {"path": "a--b/y/z.jai"}, {"path": "c--d--e/m.jai"}]
        self.assertEqual(gate.corpus_repositories(entries), ["a/b", "c/d--e"])

    def test_the_list_names_one_entry_per_project(self):
        projects = [entry["path"].split("/")[0] for entry in gate.corpus_entries()]
        self.assertEqual(len(projects), len(set(projects)))


class WorkloadFolders(unittest.TestCase):
    def test_the_reader_names_its_program_without_backslashes(self):
        with tempfile.TemporaryDirectory() as tmp, mock.patch.object(gate, "corpus_workloads", return_value=[]), \
                mock.patch.object(gate.benchgen, "generate", return_value={"main.jai": ""}):
            # A scratch folder as Windows writes it: in a Jai string `\U` would start an escape.
            scratch = Path(tmp) / "a\\Users"
            with mock.patch.object(Path, "as_posix", lambda self: str(self).replace("\\", "/")):
                gate.workloads(scratch)
            reader = (scratch / "gen-2k-meta" / "run" / "main.jai").read_text(encoding="utf-8")
            added = next(line for line in reader.splitlines() if "add_build_file" in line)
            self.assertNotIn("\\", added)

    def test_no_workload_has_a_neighbouring_program_to_scan(self):
        """jaic's unused-parameter rule reads the `.jai` files beside the entry file's folder and in the folders
        of its parent, so a workload with neighbours would count their size too."""
        with tempfile.TemporaryDirectory() as scratch:
            scratch = Path(scratch)
            corpus = scratch / "upstream"
            (corpus / "o--r").mkdir(parents=True)
            (corpus / "o--r" / "main.jai").write_text("", encoding="utf-8")
            entries = [{"path": "o--r/main.jai"}]
            # Nothing runs here, so the sandbox the projects need to run in need not exist.
            with (
                mock.patch.object(gate, "CORPUS", corpus),
                mock.patch.object(gate, "corpus_entries", return_value=entries),
                mock.patch.object(gate.Sandbox, "available", return_value=None),
            ):
                found = [w for w in gate.workloads(scratch) if w[0] not in gate.REAL_PROGRAM_NAMES]
            self.assertGreaterEqual(len(found), 10)
            for name, directory, *_ in found:
                self.assertEqual([p for p in directory.parent.iterdir() if p.is_dir()], [directory.parent / directory.name],
                                 name)


class UnusedImports(unittest.TestCase):
    def test_each_imports_one_module_and_uses_nothing_of_it(self):
        with tempfile.TemporaryDirectory() as folder:
            found = gate.unused_import_workloads(Path(folder))
            texts = {name: (directory / "main.jai").read_text(encoding="utf-8") for name, directory, _ in found}
        self.assertEqual(texts, {
            "unused-none/check": "main :: () {}\n",
            "unused-basic/check": '#import "Basic";\nmain :: () {}\n',
            "unused-file/check": '#import "File";\nmain :: () {}\n',
            "unused-hash-map/check": '#import "Extensions/Hash_Map";\nmain :: () {}\n',
            "unused-http/check": '#import "Extensions/Http";\nmain :: () {}\n',
            "unused-ui/check": '#import "Extensions/UI";\nmain :: () {}\n',
        })
        self.assertEqual({tuple(args) for *_, args in found}, {("-check",)})


class ExpectedFailure(unittest.TestCase):
    expected = {"reason": "why", "output_contains": "overflows"}

    def test_the_recorded_failure_is_skipped(self):
        outcome, text = gate.judge("p/check", self.expected, "cast of -1 overflows")
        self.assertEqual(outcome, "xfail")
        self.assertIn("why", text)

    def test_a_different_failure_still_fails(self):
        outcome, text = gate.judge("p/check", self.expected, "unresolved identifier")
        self.assertEqual(outcome, "fail")
        self.assertIn("differently", text)
        self.assertIn("unresolved identifier", text)

    def test_success_asks_for_the_entry_to_go(self):
        outcome, text = gate.judge("p/check", self.expected, None)
        self.assertEqual(outcome, "fail")
        self.assertIn("remove its expected_failure", text)

    def test_without_an_entry_nothing_changes(self):
        self.assertEqual(gate.judge("p/check", None, None)[0], "ok")
        self.assertEqual(gate.judge("p/check", None, "boom"), ("fail", "p/check: boom"))

    def test_the_corpus_lists_a_reason_and_output_for_each_entry(self):
        listed = gate.expected_failures()
        self.assertIn("666rayen999--recs/check", listed)
        for name, entry in listed.items():
            with self.subTest(name):
                self.assertTrue(entry["reason"])
                self.assertTrue(entry["output_contains"])


if __name__ == "__main__":
    unittest.main()
