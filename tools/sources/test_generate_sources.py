import itertools
import tempfile
import unittest
from pathlib import Path

from sources import generate_sources as gen
from sources.citations import Cite

SOURCE = """// A module.

// Adds one.
//
// ```jai
// inc(1);
// ```
inc :: (x: int) -> int { return x + 1; }

bare :: () {}

// Old.
// Sources: [@o/old, old.jai:1]
old :: () {}

// Shared docs.
// Sources: [@o/x, x.jai:1]
first :: () {}
second :: () {}

    // Indented.
    // Sources: [@o/y, y.jai:2]
    member :: () {}

// Nothing cites this.
// Sources: [@o/gone, g.jai:3]
lonely :: () {}
"""

FILE = "m.jai"


def row(symbol, text=SOURCE, documented=True, module="M"):
    """The `jaic -doc_gaps` row of `symbol`: it is documented where its own line is, `second` where `first` is."""
    own = symbol if symbol != "second" else "first"
    lines = text.splitlines()
    line = next(n for n, line in enumerate(lines, 1) if line.strip().startswith(own + " ::"))
    return {"module": module, "symbol": symbol, "documented": documented, "docs_file": FILE, "docs_line": line,
            "file": FILE, "line": line}


def rows(text=SOURCE):
    return [row(s, text) for s in ("inc", "old", "first", "second", "member", "lonely")] + [row("bare", text, documented=False)]


def cite(declaration, key, locator="0:00:01", tier="spoken", date="2020-01-01"):
    return Cite(declaration, key, locator, tier, date)


CITES = [
    cite("M.inc", "o/new", "a.jai:5", "code", "2022-01-01"),
    cite("M.inc", "jblow-talk", "0:10:00"),
    cite("M.old", "o/old", "old.jai:1", "code"),
    cite("M.first", "o/x", "x.jai:1", "code"),
    cite("M.second", "vid-b", "0:00:09", "screen", "2021-01-01"),
    cite("M.member", "o/y", "y.jai:2", "code"),
    cite("M.bare", "o/b", "b.jai:1", "code"),
    cite("Other.gone", "o/z", "z.jai:1", "code"),
]


class TempRoot(unittest.TestCase):
    def setUp(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        self.root = Path(d.name)
        (self.root / FILE).write_text(SOURCE, encoding="utf-8")

    def text(self):
        return (self.root / FILE).read_text(encoding="utf-8")

    def generate(self, cites=CITES, write=True):
        return gen.run(rows(self.text()), cites, self.root, write=write)


class GenerateTests(TempRoot):
    def test_a_line_is_the_best_citations_of_the_union(self):
        self.generate()
        self.assertIn("//\n// ```jai\n// inc(1);\n// ```\n// Sources: [@jblow-talk, 0:10:00], [@o/new, a.jai:5]\ninc ::", self.text())

    def test_a_line_that_is_there_is_rewritten_from_the_manifests_not_kept(self):
        self.generate()
        self.assertIn("// Old.\n// Sources: [@o/old, old.jai:1]\nold ::", self.text())
        (self.root / FILE).write_text(SOURCE.replace("[@o/old, old.jai:1]", "[@hand/written, a:1]"), encoding="utf-8")
        self.generate()
        self.assertIn("// Sources: [@o/old, old.jai:1]\nold ::", self.text())
        self.assertNotIn("hand/written", self.text())

    def test_declarations_that_share_a_comment_pool_their_citations(self):
        self.generate()
        self.assertIn("// Shared docs.\n// Sources: [@vid-b, 0:00:09], [@o/x, x.jai:1]\nfirst ::", self.text())

    def test_the_indent_of_the_declaration_is_kept(self):
        self.generate()
        self.assertIn("    // Indented.\n    // Sources: [@o/y, y.jai:2]\n    member ::", self.text())

    def test_a_declaration_without_a_doc_comment_gets_none(self):
        self.generate()
        self.assertIn("\nbare :: () {}\n", self.text())
        self.assertEqual(self.text().count("// Sources:"), 4)

    def test_a_declaration_nothing_cites_loses_its_line(self):
        self.generate()
        self.assertIn("// Nothing cites this.\nlonely ::", self.text())

    def test_a_second_run_changes_nothing(self):
        self.generate()
        first = self.text()
        again = self.generate()
        self.assertEqual(self.text(), first)
        self.assertEqual((again["added"], again["updated"], again["removed"]), (0, 0, 0))

    def test_a_dry_run_writes_nothing_and_counts_the_same(self):
        dry = self.generate(write=False)
        self.assertEqual(self.text(), SOURCE)
        self.assertEqual(dry, self.generate())

    def test_the_order_of_the_citations_does_not_change_the_file(self):
        self.generate()
        want = self.text()
        for order in itertools.islice(itertools.permutations(CITES), 30):
            (self.root / FILE).write_text(SOURCE, encoding="utf-8")
            self.generate(list(order))
            self.assertEqual(self.text(), want)

    def test_dropping_a_manifest_removes_exactly_its_citations(self):
        screen = [c for c in CITES if c.tier == "screen"]
        rest = [c for c in CITES if c.tier != "screen"]
        self.generate(rest)
        without = self.text()
        self.generate()
        self.assertNotEqual(self.text(), without)
        self.generate(rest)
        self.assertEqual(self.text(), without)
        self.assertTrue(screen)

    def test_the_cap_applies_to_the_pool(self):
        many = [cite("M.inc", f"k{i}", date=f"2020-01-0{i}") for i in range(1, 6)]
        self.generate(many)
        self.assertIn("// Sources: [@k5, 0:00:01], [@k4, 0:00:01], [@k3, 0:00:01]\ninc ::", self.text())

    def test_a_declaration_that_is_not_public_is_reported(self):
        self.assertEqual(gen.unknown_declarations(rows(), CITES), ["Other.gone"])

    def test_a_citation_of_an_excluded_owner_is_a_problem(self):
        owner = next(iter(gen.exclusions.load_owners()))
        problems = gen.manifest_problems(rows(), [Cite("M.inc", f"{owner}/repo", "a.jai:1", "code", "")], {f"{owner}/repo"})
        self.assertEqual(1, len(problems))
        self.assertIn("is not a source", problems[0])

    def test_the_summary_counts_the_changes(self):
        totals = self.generate()
        self.assertEqual((totals["added"], totals["updated"], totals["removed"], totals["files"]), (1, 1, 1, 1))


class CheckTests(TempRoot):
    def test_text_that_matches_the_manifests_has_no_problems(self):
        self.generate()
        self.assertEqual(gen.stale_files(rows(self.text()), CITES, self.root), [])

    def test_a_hand_edited_line_is_reported_with_its_file(self):
        self.generate()
        (self.root / FILE).write_text(self.text().replace("a.jai:5", "a.jai:6"), encoding="utf-8")
        self.assertEqual(gen.stale_files(rows(self.text()), CITES, self.root), [FILE])

    def test_a_line_no_manifest_produced_is_reported(self):
        self.assertEqual(gen.stale_files(rows(self.text()), CITES, self.root), [FILE])

    def test_a_stray_line_above_something_that_is_not_a_declaration_row_is_reported_and_removed(self):
        self.generate()
        text = self.text() + "\n// Stray.\n// Sources: [@o/s, s.jai:1]\nother :: () {}\n"
        (self.root / FILE).write_text(text, encoding="utf-8")
        self.assertEqual(gen.stale_files(rows(text), CITES, self.root), [FILE])
        gen.run(rows(text), CITES, self.root, write=True)
        self.assertNotIn("o/s", self.text())
        self.assertIn("// Stray.\nother ::", self.text())

    def test_manifest_problems_are_listed(self):
        known = {"o/new", "jblow-talk", "o/old", "o/x", "vid-b", "o/y", "o/b", "o/z"}
        self.assertEqual(gen.manifest_problems(rows(), CITES, known), ["Other.gone: not a public declaration"])
        bad = [cite("M.inc", "missing-key"), cite("M.inc", "o/new", "12", "code")]
        problems = gen.manifest_problems(rows(), bad, known)
        self.assertEqual(len(problems), 2)
        self.assertIn("`missing-key` has no heading", problems[0])
        self.assertIn("`[@o/new, 12]`", problems[1])


if __name__ == "__main__":
    unittest.main()
