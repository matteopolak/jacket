import tempfile
import unittest
from pathlib import Path

from sources import write_sources as ws

SOURCE = """// A module.

// Adds one.
//
// ```jai
// inc(1);
// ```
inc :: (x: int) -> int { return x + 1; }

bare :: () {}

// Old.
// Sources: [@code-1, old.jai:1]
old :: () {}

// Same.
// Sources: [@code-2, a.jai:5]
same :: () {}
"""


def row(symbol, file, line, documented=True, docs_file=None, docs_line=None, module="M"):
    return {"module": module, "symbol": symbol, "file": file, "line": line, "documented": documented,
            "docs_file": docs_file or file, "docs_line": docs_line or line}


def cite(key, path="a.jai", line=5):
    return {"key": key, "path": path, "line": line, "via": "compiler"}


class LineTests(unittest.TestCase):
    def test_the_line_lists_up_to_three_citations(self):
        self.assertEqual(ws.sources_line([cite("code-1", "src/hash.jai", 88), cite("code-9", "x.jai", 2)]),
                         "// Sources: [@code-1, src/hash.jai:88], [@code-9, x.jai:2]")


class ApplyTests(unittest.TestCase):
    def apply(self, edits):
        lines, done = ws.apply(SOURCE.splitlines(keepends=True), edits)
        return "".join(lines), done

    def test_a_line_is_added_at_the_end_of_the_doc_comment(self):
        text, done = self.apply({8: "// Sources: [@code-3, b.jai:7]"})
        self.assertIn("// ```\n// Sources: [@code-3, b.jai:7]\ninc ::", text)
        self.assertEqual(done["added"], 1)

    def test_an_existing_line_is_replaced(self):
        text, done = self.apply({14: "// Sources: [@code-4, n.jai:3]"})
        self.assertIn("// Old.\n// Sources: [@code-4, n.jai:3]\nold ::", text)
        self.assertNotIn("code-1", text)
        self.assertEqual(done["updated"], 1)

    def test_the_same_line_changes_nothing(self):
        text, done = self.apply({18: "// Sources: [@code-2, a.jai:5]"})
        self.assertEqual(text, SOURCE)
        self.assertEqual(done["same"], 1)

    def test_a_declaration_without_a_doc_comment_is_left_alone(self):
        text, done = self.apply({10: "// Sources: [@code-3, b.jai:7]"})
        self.assertEqual(text, SOURCE)
        self.assertEqual(done["skipped"], 1)

    def test_a_declaration_with_a_trailing_comment_still_gets_its_line(self):
        source = "// Doc.\nf :: () { // note\n}\n"
        lines, done = ws.apply(source.splitlines(keepends=True), {2: "// Sources: [@code-3, b.jai:7]"})
        self.assertEqual("".join(lines), "// Doc.\n// Sources: [@code-3, b.jai:7]\nf :: () { // note\n}\n")
        self.assertEqual(done["added"], 1)

    def test_several_edits_keep_their_places(self):
        text, _ = self.apply({8: "// Sources: [@code-3, b.jai:7]", 14: "// Sources: [@code-4, n.jai:3]"})
        self.assertIn("[@code-3, b.jai:7]\ninc ::", text)
        self.assertIn("[@code-4, n.jai:3]\nold ::", text)

    def test_only_comment_lines_change(self):
        text, _ = self.apply({8: "// Sources: [@code-3, b.jai:7]", 14: "// Sources: [@code-4, n.jai:3]"})

        def code(t):
            return [line for line in t.splitlines() if not line.lstrip().startswith("//")]

        self.assertEqual(code(text), code(SOURCE))

    def test_an_indented_declaration_gets_an_indented_line(self):
        lines, _ = ws.apply(["    // Doc.\n", "    thing :: 1;\n"], {2: "// Sources: [@code-3, b.jai:7]"})
        self.assertEqual(lines[1], "    // Sources: [@code-3, b.jai:7]\n")


class SiteTests(unittest.TestCase):
    def test_declarations_sharing_a_doc_site_pool_their_citations(self):
        rows = [row("a", "m.jai", 3, docs_file="impl.jai", docs_line=8), row("b", "m.jai", 4, docs_file="impl.jai", docs_line=8)]
        citations = {"M:a": [cite("code-1"), cite("code-2")], "M:b": [cite("code-2"), cite("code-3"), cite("code-4")]}
        found = ws.sites(rows, citations)
        self.assertEqual([c["key"] for c in found[("impl.jai", 8)]], ["code-1", "code-2", "code-3"])

    def test_an_undocumented_declaration_gets_nothing(self):
        self.assertEqual(ws.sites([row("a", "m.jai", 3, documented=False)], {"M:a": [cite("code-1")]}), {})


class RunTests(unittest.TestCase):
    def test_running_twice_changes_nothing_the_second_time(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            (root / "m.jai").write_text(SOURCE)
            rows = [row("inc", "m.jai", 8), row("old", "m.jai", 14)]
            citations = {"M:inc": [cite("code-3", "b.jai", 7)], "M:old": [cite("code-4", "n.jai", 3)]}
            first = ws.run(rows, citations, root, write=True)
            written = (root / "m.jai").read_text()
            # Line numbers move after a write; the second run sees the new ones.
            rows = [row("inc", "m.jai", 9), row("old", "m.jai", 15)]
            second = ws.run(rows, citations, root, write=True)
            self.assertEqual(first["files"], 1)
            self.assertEqual(second["files"], 0)
            self.assertEqual((root / "m.jai").read_text(), written)

    def test_check_writes_nothing(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            (root / "m.jai").write_text(SOURCE)
            totals = ws.run([row("inc", "m.jai", 8)], {"M:inc": [cite("code-3")]}, root, write=False)
            self.assertEqual(totals["files"], 1)
            self.assertEqual((root / "m.jai").read_text(), SOURCE)


if __name__ == "__main__":
    unittest.main()
