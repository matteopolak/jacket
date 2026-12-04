import json
import tempfile
import unittest
from pathlib import Path

from sources import claims as claim_files
from sources import media


def claim(source_id, category="jblow-streams", source="transcript", date=None, title="T", url=None, author=None):
    cite = {"source": source, "source_id": source_id, "title": title, "date": date,
            "url": url or f"https://www.youtube.com/watch?v={source_id}&t=12s"}
    if author:
        cite["author"] = author
    return {"kind": "semantics", "subject": "s", "claim": "c", "confidence": "high", "quote": "q", "cite": cite,
            "category": category}


class KeyTests(unittest.TestCase):
    def test_keys_count_per_kind_and_existing_ones_never_change(self):
        existing = {"youtube:b": "jblow-streams-7", "hn:9": "hn-3"}
        keys = media.assign_keys(existing, {"youtube:z": "jblow-streams", "youtube:b": "jblow-streams",
                                            "youtube:a": "jblow-streams", "hn:1": "hn", "x:5": "x"})
        self.assertEqual(keys["youtube:b"], "jblow-streams-7")
        self.assertEqual(keys["youtube:a"], "jblow-streams-8")
        self.assertEqual(keys["youtube:z"], "jblow-streams-9")
        self.assertEqual(keys["hn:1"], "hn-4")
        self.assertEqual(keys["x:5"], "x-1")

    def test_a_second_run_changes_nothing(self):
        new = {"youtube:a": "jblow-talks", "hn:1": "hn"}
        once = media.assign_keys({}, new)
        self.assertEqual(media.assign_keys(once, new), once)

    def test_a_source_that_appears_later_gets_the_next_number_even_if_it_sorts_first(self):
        once = media.assign_keys({}, {"youtube:m": "jblow-talks"})
        twice = media.assign_keys(once, {"youtube:m": "jblow-talks", "youtube:a": "jblow-talks"})
        self.assertEqual((twice["youtube:m"], twice["youtube:a"]), ("jblow-talks-1", "jblow-talks-2"))

    def test_post_kinds_come_from_the_claim_source(self):
        self.assertEqual(media.key_prefix(claim("hn:1", "written", "hacker-news")), "hn")
        self.assertEqual(media.key_prefix(claim("comment:a", "written", "reddit-r-jai")), "reddit")
        self.assertEqual(media.key_prefix(claim("abc")), "jblow-streams")


class LocatorTests(unittest.TestCase):
    def test_each_kind_takes_its_own_location(self):
        ok = [("code-1", "src/a.jai:12"), ("jblow-streams-3", "1:02:03"), ("community-videos-9", "0:00:07"),
              ("hn-1", ""), ("reddit-4", "17"), ("x-2", "")]
        bad = [("code-1", "12"), ("code-1", ""), ("jblow-talks-1", "12:03"), ("jblow-talks-1", ""),
               ("hn-1", "1:02:03"), ("gist-1", "a.md")]
        for key, locator in ok:
            self.assertIsNone(media.locator_problem(key, locator), (key, locator))
        for key, locator in bad:
            self.assertIsNotNone(media.locator_problem(key, locator), (key, locator))


class EntryTests(unittest.TestCase):
    def test_an_entry_does_not_depend_on_claim_order(self):
        a = claim("v1", date=None, url="https://www.youtube.com/watch?v=v1&t=900s")
        b = claim("v1", date="2020-01-02", url="https://www.youtube.com/watch?v=v1&t=5s")
        for order in ([a, b], [b, a]):
            entry = media.entries(order, {"v1": "Chan"})["youtube:v1"]
            self.assertEqual(entry["date"], "2020-01-02")
            self.assertEqual(entry["url"], "https://www.youtube.com/watch?v=v1")
            self.assertEqual(entry["author"], "Chan")

    def test_a_post_keeps_the_author_it_names(self):
        post = claim("hn:1", "written", "hacker-news", author="renox", url="https://news.ycombinator.com/item?id=1")
        entry = media.entries([post], {})["hn:1"]
        self.assertEqual((entry["author"], entry["url"]), ("renox", "https://news.ycombinator.com/item?id=1"))


class PageTests(unittest.TestCase):
    def test_pages_list_videos_and_posts_apart(self):
        post = claim("hn:1", "written", "hacker-news", date="2015-10-08", title="Primer", author="renox",
                     url="https://news.ycombinator.com/item?id=1")
        found = media.entries([claim("v1", date="2020-01-02", title="A  stream"), post], {})
        keys = media.assign_keys({}, {sid: e["prefix"] for sid, e in found.items()})
        with tempfile.TemporaryDirectory() as d:
            media.write_pages(found, keys, Path(d))
            videos = (Path(d) / "videos.md").read_text()
            posts = (Path(d) / "posts.md").read_text()
        self.assertIn("## jblow-streams-1\n\nA stream\n\nhttps://www.youtube.com/watch?v=v1\n\nDate: 2020-01-02", videos)
        self.assertNotIn("hn-1", videos)
        self.assertIn("## hn-1\n\nPrimer", posts)
        self.assertIn("Author: renox", posts)


class DateFillTests(unittest.TestCase):
    def test_a_missing_date_comes_from_the_dates_file_and_a_present_one_stays(self):
        dates = {"v1": "2018-02-05", "v2": "2019-01-01"}
        self.assertEqual(claim_files.fill_date(claim("v1"), dates)["cite"]["date"], "2018-02-05")
        self.assertEqual(claim_files.fill_date(claim("v2", date="2020-05-05"), dates)["cite"]["date"], "2020-05-05")
        self.assertIsNone(claim_files.fill_date(claim("v3"), dates)["cite"]["date"])

    def test_filling_does_not_change_the_input(self):
        original = claim("v1")
        claim_files.fill_date(original, {"v1": "2018-02-05"})
        self.assertIsNone(original["cite"]["date"])

    def test_loading_reads_every_category_skips_rejects_and_half_lines(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            (root / "jblow-talks").mkdir()
            (root / "written").mkdir()
            (root / "jblow-talks" / "v1.jsonl").write_text(json.dumps(claim("v1")) + "\n" + '{"kind": "sem')
            (root / "written" / "hn.jsonl").write_text(json.dumps(claim("hn:1", "written", "hacker-news")) + "\n\n")
            (root / "rejects.jsonl").write_text(json.dumps(claim("bad")) + "\n")
            (root / "x").mkdir()
            (root / "x" / "rejects.jsonl").write_text(json.dumps(claim("bad")) + "\n")
            loaded = claim_files.load_claims(root, {"v1": "2018-02-05"})
        self.assertEqual([(c["category"], c["cite"]["source_id"], c["cite"]["date"]) for c in loaded],
                         [("jblow-talks", "v1", "2018-02-05"), ("written", "hn:1", None)])

    def test_no_dates_file_means_no_dates(self):
        with tempfile.TemporaryDirectory() as d:
            self.assertEqual(claim_files.load_dates(Path(d)), {})


if __name__ == "__main__":
    unittest.main()
