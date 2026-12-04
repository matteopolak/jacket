import tempfile
import unittest
from pathlib import Path

from ci import check_stdlib_sources as check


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
            (Path(d) / "code.md").write_text("# Code\n\n## o/r\n\nurl\n\n## o/s\n")
            self.assertEqual(check.known_keys(Path(d)), {"o/r", "o/s"})


class CoverageTests(unittest.TestCase):
    def test_declarations_without_a_sources_line_are_counted(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            (root / "m.jai").write_text("// Doc.\n// Sources: [@o/r, a:1]\nwith :: () {}\n\n// Doc.\nwithout :: () {}\n\nbare :: () {}\n")
            rows = [{"symbol": "with", "documented": True, "docs_file": "m.jai", "docs_line": 3},
                    {"symbol": "without", "documented": True, "docs_file": "m.jai", "docs_line": 6},
                    {"symbol": "bare", "documented": False, "docs_file": "m.jai", "docs_line": 8}]
            self.assertEqual([r["symbol"] for r in check.without_sources(rows, root)], ["without", "bare"])

    def test_an_overloaded_name_counts_once_and_is_cited_when_any_overload_is(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            (root / "m.jai").write_text("// Doc.\n// Sources: [@o/r, a:1]\nf :: (a: int) {}\n\n// Doc.\nf :: (a: float) {}\n\n// Doc.\ng :: () {}\n")
            rows = [{"module": "M", "symbol": "f", "documented": True, "docs_file": "m.jai", "docs_line": 3},
                    {"module": "M", "symbol": "f", "documented": True, "docs_file": "m.jai", "docs_line": 6},
                    {"module": "M", "symbol": "g", "documented": True, "docs_file": "m.jai", "docs_line": 9}]
            self.assertEqual(check.names_without_sources(rows, root), ({("M", "g")}, 2))

    def test_an_uncited_name_is_a_problem_and_a_cited_one_is_not(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            (root / "m.jai").write_text("// Doc.\n// Sources: [@o/r, a:1]\nf :: () {}\n\n// Doc.\ng :: () {}\n")
            rows = [{"module": "M", "symbol": "f", "documented": True, "docs_file": "m.jai", "docs_line": 3},
                    {"module": "M", "symbol": "g", "documented": True, "docs_file": "m.jai", "docs_line": 6}]
            self.assertEqual(check.uncited_problems(rows, root), ["M.g: no Sources line"])


if __name__ == "__main__":
    unittest.main()
