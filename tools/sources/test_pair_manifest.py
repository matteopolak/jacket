import json
import tempfile
import unittest
from pathlib import Path

from sources import citations as cs
from sources import media
from sources import pair_manifest as pm
from sources.citations import Cite


def claim(cid, source_id="v1", start_s=65.0, date="2020-01-01", category="jblow-streams", title="A stream", kind="module_api", **extra):
    cite = {"source": "transcript", "source_id": source_id, "title": title, "date": date,
            "url": f"https://www.youtube.com/watch?v={source_id}&t={int(start_s or 0)}s", "start_s": start_s}
    cite.update(extra)
    return {"id": cid, "kind": kind, "subject": "s", "claim": "c", "confidence": "high", "quote": "q",
            "cite": cite, "category": category}


def post(cid, source_id="hn:1", date="2015-10-08", line=None):
    cite = {"source": "hacker-news", "source_id": source_id, "title": "Primer", "date": date,
            "url": "https://news.ycombinator.com/item?id=1"}
    if line:
        cite["line"] = line
    return {"id": cid, "kind": "module_api", "subject": "s", "claim": "c", "confidence": "high", "quote": "q",
            "cite": cite, "category": "written"}


def row(symbol, module="M"):
    return {"module": module, "symbol": symbol}


class LoadTests(unittest.TestCase):
    def write(self, lines):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        path = Path(d.name) / "pairs.jsonl"
        path.write_text("\n".join(lines) + "\n", encoding="utf-8")
        return path

    def test_only_kept_pairs_count_once_and_junk_is_skipped(self):
        path = self.write([
            json.dumps({"claim": "a", "declaration": "M.f", "keep": True, "why": "w"}),
            json.dumps({"claim": "a", "declaration": "M.f", "keep": True, "why": "again"}),
            json.dumps({"claim": "b", "declaration": "M.f", "keep": False, "why": "w"}),
            json.dumps({"claim": "c", "declaration": "M.g", "why": "no verdict"}),
            '{"claim": "d", "decl', "", json.dumps({"claim": "", "declaration": "M.h", "keep": True}),
        ])
        self.assertEqual(pm.load_pairs(path), [("a", "M.f")])

    def test_unverified_pairs_count_unless_dropped(self):
        path = self.write([json.dumps({"claim": "c", "declaration": "M.g"}),
                           json.dumps({"claim": "b", "declaration": "M.f", "keep": False})])
        self.assertEqual(pm.load_pairs(path, verified=False), [("c", "M.g")])

    def test_a_flagged_hit_and_a_hit_that_reads_as_c_plus_plus_are_left_out(self):
        path = self.write([
            json.dumps({"id": "i1", "claim": "a", "declaration": "M.f", "keep": True, "lang": "jai"}),
            json.dumps({"id": "i2", "claim": "b", "declaration": "M.f", "keep": True, "lang": "jai"}),
            json.dumps({"id": "i3", "claim": "c", "declaration": "M.f", "keep": True, "lang": "cpp?", "lang_why": "pane scores C++ 3 vs Jai 3"}),
            json.dumps({"id": "i4", "claim": "d", "declaration": "M.f", "keep": True, "lang": "cpp?", "lang_why": "pane scores C++ 3 vs Jai 9"}),
        ])
        self.assertEqual(pm.load_pairs(path, flagged={"i2"}), [("a", "M.f"), ("d", "M.f")])


class LocatorTests(unittest.TestCase):
    def test_a_video_is_cited_at_the_start_of_the_claim(self):
        self.assertEqual(pm.locator(claim("a", start_s=3965.6)), "1:06:05")
        self.assertEqual(pm.locator(claim("a", start_s=None, start="26:20")), "0:26:20")
        self.assertIsNone(pm.locator(claim("a", start_s=None)))

    def test_a_post_has_its_line_or_nothing(self):
        self.assertEqual(pm.locator(post("p")), "")
        self.assertEqual(pm.locator(post("p", line=17)), "17")


class TierTests(unittest.TestCase):
    def test_his_own_streams_talks_and_posts_are_spoken(self):
        self.assertEqual(pm.tier_of(claim("a", category="jblow-streams")), "spoken")
        self.assertEqual(pm.tier_of(claim("a", category="jblow-talks")), "spoken")
        self.assertEqual(pm.tier_of(claim("a", category="stream-archives")), "spoken")
        own = post("p")
        own["cite"]["source"] = "x-jblow"
        self.assertEqual(pm.tier_of(own), "spoken")

    def test_other_videos_and_posts_are_public(self):
        self.assertEqual(pm.tier_of(claim("a", category="community-videos")), "public")
        self.assertEqual(pm.tier_of(claim("a", category="interviews")), "public")
        self.assertEqual(pm.tier_of(post("p")), "public")

    def test_the_name_on_screen_is_screen_whoever_streams(self):
        self.assertEqual(pm.tier_of(claim("a", category="jblow-streams", source="ocr")), "screen")
        self.assertEqual(pm.tier_of(claim("a", category="community-videos", kind="ocr_on_screen")), "screen")

    def test_a_screen_claim_goes_to_the_ocr_manifest_and_the_rest_to_the_claims_manifest(self):
        self.assertEqual(pm.origin_of(claim("a", source="ocr")), "ocr")
        self.assertEqual(pm.origin_of(claim("a")), "claims")


class OnScreenTests(unittest.TestCase):
    def hit(self, **extra):
        return {"claim": "c", "declaration": "M.f", "keep": True, "lang": "jai", "lang_why": "", **extra}

    def test_a_hit_that_reads_as_jai_passes(self):
        self.assertTrue(pm.hit_passes(self.hit()))

    def test_a_borderline_hit_passes_only_when_jai_scores_higher(self):
        self.assertTrue(pm.hit_passes(self.hit(lang="cpp?", lang_why="pane scores C++ 8 vs Jai 14")))
        self.assertFalse(pm.hit_passes(self.hit(lang="cpp?", lang_why="pane scores C++ 1 vs Jai 1")))
        self.assertFalse(pm.hit_passes(self.hit(lang="cpp?", lang_why="")))

    def test_a_hit_that_was_not_kept_never_passes(self):
        self.assertFalse(pm.hit_passes(self.hit(keep=False)))
        self.assertFalse(pm.hit_passes(self.hit(keep=None)))


class RunTests(unittest.TestCase):
    maxDiff = None

    def setUp(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        self.sources = Path(d.name) / "sources"
        self.out = Path(d.name) / "catalogue"
        for path in (self.sources, self.out):
            path.mkdir()
        self.rows = [row("add"), row("cited"), row("bare")]
        self.claims = [claim("v1a", "AAA", 65.0, "2019-05-05", title="Old talk"), claim("v2a", "BBB", 3965.6, "2021-02-02", category="community-videos"),
                       post("p1", line=4), claim("o1", "CCC", 5.0, "2020-01-01", source="ocr"), claim("never", "DDD", start_s=None)]
        self.pairs = [("v1a", "M.add"), ("v2a", "M.add"), ("p1", "M.add"), ("o1", "M.cited"), ("never", "M.add"),
                      ("none", "M.add"), ("v1a", "Other.gone")]

    def run_it(self, write=True):
        return pm.run(self.rows, self.pairs, self.claims, self.sources, self.out, write)

    def files(self):
        return {str(p.relative_to(self.out)): p.read_text(encoding="utf-8") for p in self.out.rglob("*") if p.is_file()}

    def manifest(self, name):
        path = self.out / "citations" / name
        return cs.parse(path.read_text(encoding="utf-8")) if path.exists() else []

    def test_claims_become_rows_with_their_tier_place_and_date(self):
        self.run_it()
        keys = json.loads((self.out / "media-keys.json").read_text(encoding="utf-8"))
        self.assertEqual(self.manifest("claims.jsonl"), sorted([
            Cite("M.add", keys["youtube:AAA"], "0:01:05", "spoken", "2019-05-05"),
            Cite("M.add", keys["youtube:BBB"], "1:06:05", "public", "2021-02-02"),
            Cite("M.add", keys["hn:1"], "4", "public", "2015-10-08")]))

    def test_a_name_on_screen_goes_to_the_ocr_manifest(self):
        self.run_it()
        keys = json.loads((self.out / "media-keys.json").read_text(encoding="utf-8"))
        self.assertEqual(self.manifest("ocr.jsonl"), [Cite("M.cited", keys["youtube:CCC"], "0:00:05", "screen", "2020-01-01")])

    def test_pairs_that_cannot_be_cited_are_left_out_and_counted(self):
        summary = self.run_it()
        self.assertEqual(summary["pairs whose claim is not in the claims"], 1)
        self.assertEqual(summary["pairs whose declaration is not public"], 1)
        self.assertEqual(summary["claims without a place"], 1)
        self.assertEqual(summary["rows"], 4)

    def test_a_declaration_that_already_has_citations_still_gets_rows(self):
        self.run_it()
        self.assertEqual(len(self.manifest("claims.jsonl")), 3)

    def test_new_sources_are_added_to_the_catalogue_with_a_heading_and_url(self):
        summary = self.run_it()
        keys = json.loads((self.out / "media-keys.json").read_text(encoding="utf-8"))
        videos = (self.out / "videos.md").read_text(encoding="utf-8")
        self.assertIn(f"## {keys['youtube:AAA']}\n\nOld talk\n\nhttps://www.youtube.com/watch?v=AAA\n\nDate: 2019-05-05", videos)
        self.assertIn(f"## {keys['hn:1']}\n", (self.out / "posts.md").read_text(encoding="utf-8"))
        self.assertNotIn("DDD", (self.out / "media-keys.json").read_text(encoding="utf-8"))
        self.assertEqual(summary["sources added to the catalogue"], 4)

    def test_a_source_already_in_the_catalogue_keeps_its_key(self):
        (self.out / "media-keys.json").write_text(json.dumps({"youtube:AAA": "kept-key"}), encoding="utf-8")
        self.run_it()
        self.assertIn("kept-key", {c.key for c in self.manifest("claims.jsonl")})

    def test_a_second_run_changes_nothing(self):
        self.run_it()
        files = self.files()
        again = self.run_it()
        self.assertEqual(files, self.files())
        self.assertEqual(again["sources added to the catalogue"], 0)

    def test_the_order_of_the_pairs_does_not_change_the_manifest(self):
        self.run_it()
        want = (self.out / "citations/claims.jsonl").read_text(encoding="utf-8")
        self.pairs.reverse()
        self.claims.reverse()
        self.run_it()
        self.assertEqual((self.out / "citations/claims.jsonl").read_text(encoding="utf-8"), want)

    def test_a_dry_run_writes_nothing_and_reports_the_same_counts(self):
        dry = self.run_it(write=False)
        self.assertEqual(list(self.out.iterdir()), [])
        self.assertEqual(dry, self.run_it())

    def test_an_origin_with_no_rows_has_no_manifest_file(self):
        self.pairs = [("v1a", "M.add")]
        self.run_it()
        self.assertFalse((self.out / "citations/ocr.jsonl").exists())


class KeyTests(unittest.TestCase):
    def test_the_key_of_a_cited_video_is_the_one_the_catalogue_gives(self):
        found = media.entries([claim("a", "AAA", date="2019-05-05", title="Old talk")], {})
        self.assertEqual(media.assign_keys({}, found)["youtube:AAA"], "jblow-streams-2019-05-05-old-talk")


if __name__ == "__main__":
    unittest.main()
