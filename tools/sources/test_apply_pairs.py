import json
import tempfile
import unittest
from pathlib import Path

from sources import apply_pairs as ap
from sources import media


def claim(cid, source_id="v1", start_s=65.0, date="2020-01-01", category="jblow-streams", title="A stream", **extra):
    cite = {"source": "transcript", "source_id": source_id, "title": title, "date": date,
            "url": f"https://www.youtube.com/watch?v={source_id}&t={int(start_s or 0)}s", "start_s": start_s}
    cite.update(extra)
    return {"id": cid, "kind": "module_api", "subject": "s", "claim": "c", "confidence": "high", "quote": "q",
            "cite": cite, "category": category}


def post(cid, source_id="hn:1", date="2015-10-08", line=None):
    cite = {"source": "hacker-news", "source_id": source_id, "title": "Primer", "date": date,
            "url": "https://news.ycombinator.com/item?id=1"}
    if line:
        cite["line"] = line
    return {"id": cid, "kind": "module_api", "subject": "s", "claim": "c", "confidence": "high", "quote": "q",
            "cite": cite, "category": "written"}


def row(symbol, line, module="M", documented=True, file="m.jai"):
    return {"module": module, "symbol": symbol, "documented": documented, "docs_file": file, "docs_line": line}


SOURCE = """// Adds.
add :: () {}

// Has one.
// Sources: [@o/r, a.jai:1]
cited :: () {}

// Shares.
// Docs.
first :: () {}
second :: () {}

bare :: () {}
"""


def rows_of(text):
    """The declaration rows `jaic -doc_gaps` would give for `SOURCE` after lines were added to it."""
    at = {name: n for n, line in enumerate(text.splitlines(), 1) for name in ("add", "cited", "first", "bare")
          if line.startswith(name + " ::")}
    return [row("add", at["add"]), row("cited", at["cited"]), row("first", at["first"]), row("second", at["first"]),
            row("bare", at["bare"], documented=False)]



class LoadTests(unittest.TestCase):
    def write(self, lines):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        path = Path(d.name) / "pairs.jsonl"
        path.write_text("\n".join(lines) + "\n")
        return path

    def test_only_kept_pairs_count_once_and_junk_is_skipped(self):
        path = self.write([
            json.dumps({"claim": "a", "declaration": "M.f", "keep": True, "why": "w"}),
            json.dumps({"claim": "a", "declaration": "M.f", "keep": True, "why": "again"}),
            json.dumps({"claim": "b", "declaration": "M.f", "keep": False, "why": "w"}),
            json.dumps({"claim": "c", "declaration": "M.g", "why": "no verdict"}),
            '{"claim": "d", "decl', "", json.dumps({"claim": "", "declaration": "M.h", "keep": True}),
        ])
        self.assertEqual(ap.load_pairs(path), [("a", "M.f")])

    def test_unverified_pairs_count_unless_dropped(self):
        path = self.write([json.dumps({"claim": "c", "declaration": "M.g"}),
                           json.dumps({"claim": "b", "declaration": "M.f", "keep": False})])
        self.assertEqual(ap.load_pairs(path, verified=False), [("c", "M.g")])


class LocatorTests(unittest.TestCase):
    def test_a_video_is_cited_at_the_start_of_the_claim(self):
        self.assertEqual(ap.locator(claim("a", start_s=3965.6)), "1:06:05")
        self.assertEqual(ap.locator(claim("a", start_s=None, start="26:20")), "0:26:20")
        self.assertIsNone(ap.locator(claim("a", start_s=None)))

    def test_a_post_has_its_line_or_nothing(self):
        self.assertEqual(ap.locator(post("p")), "")
        self.assertEqual(ap.locator(post("p", line=17)), "17")

    def test_citations(self):
        self.assertEqual(ap.citation("k", "0:00:05"), "[@k, 0:00:05]")
        self.assertEqual(ap.citation("k", ""), "[@k]")


class ChooseTests(unittest.TestCase):
    DATES = {"youtube:a": "2019-01-01", "youtube:b": "2021-01-01", "youtube:c": "2020-01-01", "youtube:d": ""}

    def ids(self, claims, limit=3):
        return [c["id"] for c in ap.choose(claims, self.DATES, limit)]

    def test_different_sources_first_and_the_newest_first(self):
        claims = [claim("a1", "a"), claim("a2", "a", start_s=900), claim("b1", "b"), claim("c1", "c"), claim("d1", "d")]
        self.assertEqual(self.ids(claims), ["b1", "c1", "a1"])

    def test_a_source_with_no_date_comes_last(self):
        self.assertEqual(self.ids([claim("d1", "d"), claim("a1", "a")]), ["a1", "d1"])

    def test_the_earliest_claim_of_a_source_stands_for_it(self):
        self.assertEqual(self.ids([claim("late", "a", start_s=500), claim("early", "a", start_s=5)], limit=1), ["early"])

    def test_more_claims_of_the_same_sources_fill_what_is_left(self):
        claims = [claim("a1", "a"), claim("a2", "a", start_s=900), claim("b1", "b")]
        self.assertEqual(self.ids(claims), ["b1", "a1", "a2"])

    def test_the_same_place_is_not_cited_twice_and_a_timeless_claim_is_never_chosen(self):
        claims = [claim("a1", "a"), claim("a2", "a"), claim("a3", "a", start_s=None)]
        self.assertEqual(self.ids(claims), ["a1"])

    def test_the_same_inputs_give_the_same_choice_in_any_order(self):
        claims = [claim("a1", "a"), claim("b1", "b"), claim("c1", "c"), claim("d1", "d")]
        self.assertEqual(self.ids(claims), self.ids(list(reversed(claims))))


class RunTests(unittest.TestCase):
    maxDiff = None

    def setUp(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        self.root = Path(d.name) / "repo"
        self.sources = Path(d.name) / "sources"
        self.out = Path(d.name) / "catalogue"
        for path in (self.root, self.sources, self.out):
            path.mkdir()
        (self.root / "m.jai").write_text(SOURCE)
        self.claims = [claim("v1a", "AAA", 65.0, "2019-05-05", title="Old talk"), claim("v2a", "BBB", 3965.6, "2021-02-02", title="New talk"),
                       post("p1", line=4), claim("v3a", "CCC", 5.0, "2020-01-01", title="Shared"), claim("v4a", "DDD", 7.0, "2018-01-01"),
                       claim("v5a", "EEE", 9.0, "2022-02-02")]
        self.pairs = [("v1a", "M.add"), ("v2a", "M.add"), ("p1", "M.add"), ("v3a", "M.cited"), ("v5a", "M.second"),
                      ("v4a", "M.first"), ("v4a", "M.bare"), ("none", "M.add"), ("v1a", "Other.gone")]

    def run_it(self, write=True):
        return ap.run(rows_of((self.root / "m.jai").read_text()), self.pairs, self.claims, self.sources, self.out, self.root, write)

    def test_a_declaration_without_sources_gets_a_line_with_the_newest_sources(self):
        summary = self.run_it()
        text = (self.root / "m.jai").read_text()
        keys = json.loads((self.out / "media-keys.json").read_text())
        new, old, hn = keys["youtube:BBB"], keys["youtube:AAA"], keys["hn:1"]
        self.assertIn(f"// Adds.\n// Sources: [@{new}, 1:06:05], [@{old}, 0:01:05], [@{hn}, 4]\nadd :: () {{}}", text)
        self.assertEqual(summary["Sources lines added"], 2)

    def test_a_declaration_that_has_sources_is_left_alone(self):
        self.run_it()
        self.assertIn("// Has one.\n// Sources: [@o/r, a.jai:1]\ncited :: () {}", (self.root / "m.jai").read_text())
        self.assertNotIn("CCC", (self.out / "media-keys.json").read_text())

    def test_declarations_sharing_a_comment_pool_their_claims(self):
        self.run_it()
        keys = json.loads((self.out / "media-keys.json").read_text())
        text = (self.root / "m.jai").read_text()
        self.assertIn(f"// Docs.\n// Sources: [@{keys['youtube:EEE']}, 0:00:09], [@{keys['youtube:DDD']}, 0:00:07]\nfirst :: ()", text)

    def test_an_undocumented_declaration_is_not_given_a_comment(self):
        self.run_it()
        self.assertIn("\nbare :: () {}\n", (self.root / "m.jai").read_text())

    def test_new_sources_are_added_to_the_catalogue_with_a_heading_and_url(self):
        summary = self.run_it()
        keys = json.loads((self.out / "media-keys.json").read_text())
        videos = (self.out / "videos.md").read_text()
        self.assertIn(f"## {keys['youtube:AAA']}\n\nOld talk\n\nhttps://www.youtube.com/watch?v=AAA\n\nDate: 2019-05-05", videos)
        self.assertIn(f"## {keys['hn:1']}\n", (self.out / "posts.md").read_text())
        self.assertEqual(summary["sources added to the catalogue"], 5)

    def test_a_source_already_in_the_catalogue_keeps_its_key(self):
        (self.out / "media-keys.json").write_text(json.dumps({"youtube:AAA": "kept-key"}))
        self.run_it()
        self.assertIn("[@kept-key, 0:01:05]", (self.root / "m.jai").read_text())

    def test_a_second_run_changes_nothing(self):
        self.run_it()
        files = {p.name: p.read_text() for p in [*self.root.iterdir(), *self.out.iterdir()]}
        again = self.run_it()
        self.assertEqual(files, {p.name: p.read_text() for p in [*self.root.iterdir(), *self.out.iterdir()]})
        self.assertEqual((again["Sources lines added"], again["sources added to the catalogue"]), (0, 0))

    def test_a_dry_run_writes_nothing_and_reports_the_same_counts(self):
        dry = self.run_it(write=False)
        self.assertEqual((self.root / "m.jai").read_text(), SOURCE)
        self.assertEqual(list(self.out.iterdir()), [])
        self.assertEqual(dry, self.run_it())

    def test_the_summary_counts_what_was_left_out(self):
        summary = self.run_it(write=False)
        self.assertEqual(summary["pairs whose claim is not in the claims"], 1)
        self.assertEqual(summary["pairs whose declaration is not public"], 1)
        self.assertEqual(summary["declarations without a doc comment"], 1)
        self.assertEqual(summary["doc comments without a Sources line"], 2)


class KeyTests(unittest.TestCase):
    def test_the_key_of_a_cited_video_is_the_one_the_catalogue_gives(self):
        found = media.entries([claim("a", "AAA", date="2019-05-05", title="Old talk")], {})
        self.assertEqual(media.assign_keys({}, found)["youtube:AAA"], "jblow-streams-2019-05-05-old-talk")


if __name__ == "__main__":
    unittest.main()
