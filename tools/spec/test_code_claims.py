import tempfile
import unittest
from pathlib import Path

from spec import code_claims

KEYS = {"https://github.com/o/r@abc123": "o/r"}
FILE = 'main :: () {\n    print("%\\n", 8 / 3); // => 2\n}\n'


def entry(**kw):
    base = {"repo": "o/r", "path": "a.jai", "line": 2, "subject": "arithmetic division", "claim": "8 / 3 is 2.",
            "quote": 'print("%\\n", 8 / 3);', "how": "stated", "result": "// => 2"}
    return {**base, **kw}


class EvidenceTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        (self.root / "o--r").mkdir()
        (self.root / "o--r" / "a.jai").write_text(FILE, encoding="utf-8")

    def build(self, *entries):
        return code_claims.build(list(entries), KEYS, self.root, {})

    def test_an_entry_becomes_a_claim_citing_the_line_of_the_pinned_repository(self):
        claims = self.build(entry(code=['print("%\\n", 8 / 3); // => 2']))["o--r"]
        self.assertEqual(len(claims), 1)
        claim = claims[0]
        self.assertEqual((claim["cite"]["source_id"], claim["cite"]["line"]), ("https://github.com/o/r@abc123", "a.jai:2"))
        self.assertEqual(claim["cite"]["url"], "https://github.com/o/r/blob/abc123/a.jai#L2")
        self.assertEqual((claim["subject"], claim["confidence"], claim["category" if "category" in claim else "kind"]), ("arithmetic division", "high", "semantics"))
        self.assertEqual(claim["code"], 'print("%\\n", 8 / 3); // => 2')

    def test_an_entry_the_file_does_not_bear_out_is_reported(self):
        for bad, why in ((entry(quote="8 / 4"), "quote is not on that line"), (entry(line=3), "quote is not on that line"),
                         (entry(line=9), "the file has"), (entry(path="b.jai"), "no such file"),
                         (entry(result="// => 3"), "result text is not in the file"),
                         (entry(code=["x := 1;"]), "example line is not in the file"),
                         (entry(how="run"), "needs `program` and `output`"), (entry(repo="x/y"), "not a pinned repository")):
            with self.assertRaises(code_claims.EvidenceError) as raised:
                self.build(bad)
            self.assertIn(why, str(raised.exception))

    def test_the_precedence_page_has_a_row_per_pair_with_its_numbered_references(self):
        rows = [entry(binds=[["*", "-"], ["||", "&&"]]), entry(line=1, quote="main :: () {", binds=[["*", "-"]])]
        page = code_claims.precedence_page(rows, KEYS)
        self.assertIn("| `*` | `-` |[1][2] |", page)
        self.assertIn("| `\\|\\|` | `&&` |[1] |", page)
        self.assertTrue(page.endswith("[1]: @o/r a.jai:2\n[2]: @o/r a.jai:1\n"), page)


if __name__ == "__main__":
    unittest.main()
