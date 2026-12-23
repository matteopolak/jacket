import tempfile
import unittest
from pathlib import Path

from ci import check_stdlib_sources as check
from sources import citations as manifests


class ReferenceTests(unittest.TestCase):
    def test_a_cited_key_without_a_heading_is_reported_with_its_page_and_line(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            pages = root / "docs/spec/statements"
            pages.mkdir(parents=True)
            (pages / "defer.md").write_text("# defer\n\nRuns at exit.[1][2]\n\n[1]: @a-2019-01-01-t 0:01:02\n[2]: @b-2019-01-01-gone\n", encoding="utf-8")
            problems = check.reference_problems(pages, {"a-2019-01-01-t"}, root)
            self.assertEqual(problems, [f"{Path('docs/spec/statements/defer.md')}:6: `b-2019-01-01-gone` has no heading in docs/sources"])

    def test_a_page_whose_keys_all_have_headings_passes(self):
        with tempfile.TemporaryDirectory() as d:
            pages = Path(d)
            (pages / "x.md").write_text("Rule.[1]\n\n[1]: @a-2019-01-01-t 0:01:02\n", encoding="utf-8")
            self.assertEqual(check.reference_problems(pages, {"a-2019-01-01-t"}, pages), [])


class KeyTests(unittest.TestCase):
    def test_a_key_without_a_heading_is_reported_with_its_place(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            path = root / "stdlib" / "M" / "module.jai"
            files = {path: "// Docs.\n// Sources: [@o/r, a.jai:2], [@o/gone, b.jai:3]\nf :: () {}\n"}
            problems = check.unknown_keys(files, {"o/r"}, root)
            self.assertEqual(problems, [f"{Path('stdlib/M/module.jai')}:2: `o/gone` has no heading in docs/sources"])

    def test_a_location_that_does_not_fit_its_key_is_reported(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            known = {"o/r", "jblow-2019-06-12-color", "hn-2015-10-08-t-2"}
            line = "// Sources: [@o/r, 12], [@jblow-2019-06-12-color, a.jai:2], [@hn-2015-10-08-t-2, 12], [@hn-2015-10-08-t-2], [@jblow-2019-06-12-color, 0:41:07]\n"
            problems = check.unknown_keys({root / "m.jai": line + "f :: () {}\n"}, known, root)
            self.assertEqual(len(problems), 2)
            self.assertIn("`[@o/r, 12]`", problems[0])
            self.assertIn("`[@jblow-2019-06-12-color, a.jai:2]`", problems[1])

    def test_text_that_is_not_a_sources_comment_is_ignored(self):
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "m.jai"
            files = {path: 'x :: "Sources: [@nothing, a:1]";\n// Not a citation: [@nothing, a:1]\n'}
            self.assertEqual(check.unknown_keys(files, set(), Path(d)), [])

    def test_keys_are_the_headings_of_the_catalogue(self):
        with tempfile.TemporaryDirectory() as d:
            (Path(d) / "code.md").write_text("# Code\n\n## o/r\n\nurl\n\n## o/s\n", encoding="utf-8")
            self.assertEqual(check.known_keys(Path(d)), {"o/r", "o/s"})


class GeneratedTests(unittest.TestCase):
    ROWS = [{"module": "M", "symbol": "f", "documented": True, "docs_file": "stdlib/M/module.jai", "docs_line": 3}]

    def setUp(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        self.root = Path(d.name)
        (self.root / "stdlib/M").mkdir(parents=True)
        self.source = self.root / "stdlib/M/module.jai"
        self.dir = self.root / "citations"
        self.dir.mkdir()

    def manifest(self, *cites):
        manifests.write(self.dir / "code.jsonl", cites)

    def test_a_file_that_matches_the_manifests_has_no_problems(self):
        cite = manifests.Cite("M.f", "o/r", "a.jai:1", "code", "")
        self.manifest(cite)
        self.source.write_text("// Doc.\n// Sources: [@o/r, a.jai:1]\nf :: () {}\n", encoding="utf-8")
        self.assertEqual(check.stale_problems(self.ROWS, [cite], self.root), [])
        self.assertEqual(check.manifest_problems(self.ROWS, self.dir, {"o/r"}), [])

    def test_a_file_that_differs_from_the_manifests_is_reported(self):
        cite = manifests.Cite("M.f", "o/r", "a.jai:1", "code", "")
        self.source.write_text("// Doc.\n// Sources: [@o/r, a.jai:2]\nf :: () {}\n", encoding="utf-8")
        problems = check.stale_problems(self.ROWS, [cite], self.root)
        self.assertEqual(len(problems), 1)
        self.assertIn("stdlib/M/module.jai", problems[0])

    def test_a_manifest_row_with_an_unknown_key_or_declaration_is_reported(self):
        self.manifest(manifests.Cite("M.f", "o/gone", "a.jai:1", "code", ""), manifests.Cite("M.g", "o/r", "a.jai:1", "code", ""))
        problems = check.manifest_problems(self.ROWS, self.dir, {"o/r"})
        self.assertEqual(sorted(p.split(":")[0] for p in problems), ["M.f", "M.g"])

    def test_a_manifest_that_is_not_sorted_or_not_json_is_reported(self):
        (self.dir / "code.jsonl").write_text("not json\n", encoding="utf-8")
        self.assertEqual(len(check.manifest_problems(self.ROWS, self.dir, set())), 1)


class CoverageTests(unittest.TestCase):
    def test_declarations_without_a_sources_line_are_counted(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            (root / "m.jai").write_text("// Doc.\n// Sources: [@o/r, a:1]\nwith :: () {}\n\n// Doc.\nwithout :: () {}\n\nbare :: () {}\n", encoding="utf-8")
            rows = [{"symbol": "with", "documented": True, "docs_file": "m.jai", "docs_line": 3},
                    {"symbol": "without", "documented": True, "docs_file": "m.jai", "docs_line": 6},
                    {"symbol": "bare", "documented": False, "docs_file": "m.jai", "docs_line": 8}]
            self.assertEqual([r["symbol"] for r in check.without_sources(rows, root)], ["without", "bare"])

    def test_an_overloaded_name_counts_once_and_is_cited_when_any_overload_is(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            (root / "m.jai").write_text("// Doc.\n// Sources: [@o/r, a:1]\nf :: (a: int) {}\n\n// Doc.\nf :: (a: float) {}\n\n// Doc.\ng :: () {}\n", encoding="utf-8")
            rows = [{"module": "M", "symbol": "f", "documented": True, "docs_file": "m.jai", "docs_line": 3},
                    {"module": "M", "symbol": "f", "documented": True, "docs_file": "m.jai", "docs_line": 6},
                    {"module": "M", "symbol": "g", "documented": True, "docs_file": "m.jai", "docs_line": 9}]
            self.assertEqual(check.names_without_sources(rows, root), ({("M", "g")}, 2))

    def test_an_uncited_name_is_a_problem_and_a_cited_one_is_not(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            (root / "m.jai").write_text("// Doc.\n// Sources: [@o/r, a:1]\nf :: () {}\n\n// Doc.\ng :: () {}\n", encoding="utf-8")
            rows = [{"module": "M", "symbol": "f", "documented": True, "docs_file": "m.jai", "docs_line": 3},
                    {"module": "M", "symbol": "g", "documented": True, "docs_file": "m.jai", "docs_line": 6}]
            self.assertEqual(check.uncited_problems(rows, root), ["M.g: no Sources line"])

    def test_a_format_sources_line_sources_the_data_declarations_of_its_module(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            (root / "stdlib/M").mkdir(parents=True)
            (root / "stdlib/M/module.jai").write_text("// Tables.\n// Format sources: [@spec-x-y], [@spec-x-z]\n\n#load \"a.jai\";\n", encoding="utf-8")
            (root / "m.jai").write_text("MAGIC :: 1;\nf :: () {}\n", encoding="utf-8")
            rows = [{"module": "M", "symbol": "MAGIC", "kind": "constant", "documented": False, "docs_file": "m.jai", "docs_line": 1},
                    {"module": "M", "symbol": "VERBOSE", "kind": "parameter", "documented": False, "docs_file": "m.jai", "docs_line": 1},
                    {"module": "M", "symbol": "f", "kind": "procedure", "documented": False, "docs_file": "m.jai", "docs_line": 2},
                    {"module": "N", "symbol": "MAGIC", "kind": "constant", "documented": False, "docs_file": "m.jai", "docs_line": 1}]
            self.assertEqual(check.format_sources("M", root), ["spec-x-y", "spec-x-z"])
            self.assertEqual(check.uncited_problems(rows, root), ["M.VERBOSE: no Sources line", "M.f: no Sources line", "N.MAGIC: no Sources line"])

    def test_a_format_sources_line_is_only_read_in_the_top_comment_block(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            (root / "stdlib/M").mkdir(parents=True)
            (root / "stdlib/M/module.jai").write_text("// Tables.\n\n// Format sources: [@spec-x-y]\n", encoding="utf-8")
            self.assertEqual(check.format_sources("M", root), [])

    def test_a_format_sources_key_needs_a_heading_but_no_location(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            path = root / "stdlib/M/module.jai"
            files = {path: "// Format sources: [@spec-x-y], [@spec-gone]\n"}
            problems = check.unknown_keys(files, {"spec-x-y"}, root)
            self.assertEqual(problems, [f"{Path('stdlib/M/module.jai')}:1: `spec-gone` has no heading in docs/sources"])


if __name__ == "__main__":
    unittest.main()
