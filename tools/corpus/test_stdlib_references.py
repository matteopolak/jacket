import os

import tempfile
import unittest
from pathlib import Path

from corpus import stdlib_references as sr


def repo(root: Path, name: str, source="repos/github") -> sr.Repo:
    path = root / name
    path.mkdir(parents=True, exist_ok=True)
    return sr.Repo(f"github/{name}", path, f"https://github.com/{name}", "abc", False, source)


class EntryPointTests(unittest.TestCase):
    def test_files_with_main_come_first_and_the_shallowest_first(self):
        with tempfile.TemporaryDirectory() as d:
            r = repo(Path(d), "a--b")
            (r.path / "src").mkdir()
            (r.path / "src" / "deep.jai").write_text("main :: () {}\n", encoding="utf-8")
            (r.path / "top.jai").write_text("  main :: () {}\n", encoding="utf-8")
            (r.path / "module.jai").write_text("x :: 1;\n", encoding="utf-8")
            (r.path / "notes.jai").write_text("// main :: nothing\ny :: 2;\n", encoding="utf-8")
            found = sr.entry_points(r.path, 5)
            self.assertEqual([p.name for p in found], ["top.jai", "deep.jai", "module.jai"])

    def test_the_limit_applies(self):
        with tempfile.TemporaryDirectory() as d:
            r = repo(Path(d), "a--b")
            for n in range(5):
                (r.path / f"m{n}.jai").write_text("main :: () {}\n", encoding="utf-8")
            self.assertEqual(len(sr.entry_points(r.path, 2)), 2)


class TextOnlyTests(unittest.TestCase):
    def test_a_text_only_repository_is_never_planned_for_checking(self):
        with tempfile.TemporaryDirectory() as d:
            sources = Path(d) / "sources"
            (sources / "inventory").mkdir(parents=True)
            (sources / "inventory/high-risk-review.tsv").write_text(
                "# repo\tdecision\treason\nA/B\ttext-only\tbuild scripts\nC/D\texcluded\tvendors modules\n", encoding="utf-8")
            self.assertEqual(sr.text_only_repos(sources), {"a--b"})
            r = repo(Path(d), "a--b")
            (r.path / "main.jai").write_text("main :: () {}\n", encoding="utf-8")
            r.checkable = False
            self.assertEqual(sr.plan([r], [], Path(d), 3, ""), [])


class PlanTests(unittest.TestCase):
    def test_a_repository_with_a_case_is_checked_through_it_only(self):
        with tempfile.TemporaryDirectory() as d:
            corpus = Path(d) / "corpus"
            r = repo(corpus, "o--p", "corpus/upstream")
            r.id = "corpus/o--p"
            (r.path / "main.jai").write_text("main :: () {}\n", encoding="utf-8")
            (r.path / "other.jai").write_text("main :: () {}\n", encoding="utf-8")
            other = repo(Path(d) / "gh", "q--r")
            (other.path / "main.jai").write_text("main :: () {}\n", encoding="utf-8")
            cases = [{"id": "p-case", "path": "o--p/main.jai", "mode": "check", "args": ["-os", "windows"]}]
            units = sr.plan([r, other], cases, corpus, 3, "")
            self.assertEqual([(u.repo, u.entry.name, u.args) for u in units],
                             [("corpus/o--p", "main.jai", ["-os", "windows"]), ("github/q--r", "main.jai", [])])


class AttributeTests(unittest.TestCase):
    def test_a_use_goes_to_the_repository_whose_folder_holds_the_file(self):
        with tempfile.TemporaryDirectory() as d:
            a = repo(Path(d), "a--a")
            b = repo(Path(d), "b--b")
            roots = [(os.path.realpath(r.path) + os.sep, r) for r in (a, b)]
            ref = {"module": "Basic", "name": "print", "kind": "procedure", "declared": {"file": "Basic/module.jai", "line": 3},
                   "used": {"file": str(b.path / "src" / "x.jai"), "line": 7, "column": 5}}
            outside = {**ref, "used": {"file": "/nowhere/y.jai", "line": 1, "column": 1}}
            rows = sr.attribute([ref, outside], roots)
            self.assertEqual(len(rows), 1)
            self.assertEqual((rows[0]["repo"], rows[0]["file"], rows[0]["line"]), ("github/b--b", "src/x.jai", 7))


if __name__ == "__main__":
    unittest.main()
