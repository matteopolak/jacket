import json
import tempfile
import unittest
from pathlib import Path

from sources import claims as claim_files
from sources import keys as source_keys
from sources import media


def claim(source_id, category="jblow-streams", source="transcript", date=None, title="T", url=None, author=None):
    cite = {"source": source, "source_id": source_id, "title": title, "date": date,
            "url": url or f"https://www.youtube.com/watch?v={source_id}&t=12s"}
    if author:
        cite["author"] = author
    return {"kind": "semantics", "subject": "s", "claim": "c", "confidence": "high", "quote": "q", "cite": cite,
            "category": category}


class KeyTests(unittest.TestCase):
    def found(self, *claims):
        return media.entries(list(claims), {})

    def test_a_video_key_is_channel_date_and_title(self):
        found = self.found(claim("v1", date="2019-06-12", title="Color animation editor", author="Jonathan Blow"))
        self.assertEqual(media.assign_keys({}, found), {"youtube:v1": "jblow-2019-06-12-color-animation-editor"})

    def test_a_video_without_a_date_has_a_date_free_key(self):
        found = self.found(claim("v1", title="Some talk", author="Valigo"))
        self.assertEqual(media.assign_keys({}, found)["youtube:v1"], "valigo-some-talk")

    def test_posts_name_the_site_date_title_and_id(self):
        hn = claim("hn:10352876", "written", "hacker-news", date="2015-10-08", title="JAI Primer: A Programming Language for Games",
                   url="https://news.ycombinator.com/item?id=10352876")
        reddit = claim("comment:gclktwv", "written", "reddit-r-jai", date="2020-11-17", title="r/Jai threads",
                       url="https://www.reddit.com/r/Jai/comments/jvd6p9/sharing_some_code_written_in_jai/gclktwv/")
        x = claim("x:1180143117489410050", "written", "x-jblow", date="2019-10-04", title="Jonathan Blow posts 118014")
        gist = claim("gist:179bc2b9de28ee75d60e698b0d6cc431/README.md", "written", "gists", title="Gist 179bc2b9de28ee75d60e698b0d6cc431")
        keys = media.assign_keys({}, self.found(hn, reddit, x, gist))
        self.assertEqual(keys["hn:10352876"], "hn-2015-10-08-jai-primer-programming-language-games-10352876")
        self.assertEqual(keys["comment:gclktwv"], "reddit-2020-11-17-sharing-some-code-written-jai-gclktwv")
        self.assertEqual(keys["x:1180143117489410050"], "x-2019-10-04-1180143117489410050")
        self.assertEqual(keys["gist:179bc2b9de28ee75d60e698b0d6cc431/README.md"], "gist-readme-md-179bc2b9de")

    def test_x_posts_of_any_author_share_the_x_form(self):
        post = claim("x:2128815100828217607", "written", "x-posts", date="2026-12-04", title="A post about scopes")
        keys = media.assign_keys({}, self.found(post))
        self.assertEqual(keys["x:2128815100828217607"], "x-2026-12-04-2128815100828217607")

    def test_two_videos_with_one_form_get_different_keys(self):
        found = self.found(claim("AbC123", date="2019-01-01", title="Stream", author="Valigo"),
                           claim("xyZ789", date="2019-01-01", title="Stream", author="Valigo"))
        keys = media.assign_keys({}, found)
        self.assertEqual(len(set(keys.values())), 2)
        self.assertEqual(keys["youtube:AbC123"], "valigo-2019-01-01-stream")
        self.assertEqual(keys["youtube:xyZ789"], "valigo-2019-01-01-stream-xyz789")

    def test_existing_keys_never_change_even_when_the_title_or_date_does(self):
        old = {"youtube:v1": "valigo-old-name"}
        found = self.found(claim("v1", date="2020-01-01", title="New name", author="Valigo"),
                           claim("v2", date="2020-01-02", title="Other", author="Valigo"))
        keys = media.assign_keys(old, found)
        self.assertEqual(keys["youtube:v1"], "valigo-old-name")
        self.assertEqual(keys["youtube:v2"], "valigo-2020-01-02-other")

    def test_a_second_run_changes_nothing(self):
        found = self.found(claim("v1", title="A talk", author="X"), claim("hn:1", "written", "hacker-news", title="Hi"))
        once = media.assign_keys({}, found)
        self.assertEqual(media.assign_keys(once, found), once)

    def test_a_channel_named_like_a_post_site_does_not_look_like_a_post(self):
        found = self.found(claim("v1", date="2020-01-01", title="Hello", author="HN"))
        key = media.assign_keys({}, found)["youtube:v1"]
        self.assertEqual(keys_kind(key), "video")

    def test_post_kinds_come_from_the_claim_source(self):
        self.assertEqual(media.key_prefix(claim("hn:1", "written", "hacker-news")), "hn")
        self.assertEqual(media.key_prefix(claim("comment:a", "written", "reddit-r-jai")), "reddit")
        self.assertEqual(media.key_prefix(claim("abc")), "jblow-streams")


def keys_kind(key):
    return source_keys.kind_of(key)


class CitedKeyTests(unittest.TestCase):
    def test_the_keys_cited_in_pages_are_collected_once(self):
        with tempfile.TemporaryDirectory() as d:
            pages = Path(d)
            (pages / "a.md").write_text("Rule.[1][2]\n\n[1]: @jblow-2019-06-12-color 0:41:07\n[2]: @hn-2015-10-08-t-2\n", encoding="utf-8")
            (pages / "b.md").write_text("Rule.[1]\nPlain text. [@not-a-reference]\n\n[1]: @jblow-2019-06-12-color 0:50:00\n", encoding="utf-8")
            self.assertEqual(media.cited_keys(pages), {"jblow-2019-06-12-color", "hn-2015-10-08-t-2"})


class LocatorTests(unittest.TestCase):
    def test_each_kind_takes_its_own_location(self):
        ok = [("tsoding/markut", "src/a.jai:12"), ("jblow-2019-06-12-color", "1:02:03"), ("valigo-2025-01-19-taskbar", "0:00:07"),
              ("hn-2015-10-08-primer-1", ""), ("reddit-2020-11-17-x-ab", "17"), ("x-2019-10-04-1", "")]
        bad = [("tsoding/markut", "12"), ("tsoding/markut", ""), ("jblow-2019-06-12-color", "12:03"), ("jblow-2019-06-12-color", ""),
               ("hn-2015-10-08-primer-1", "1:02:03"), ("gist-readme-179bc2b9de", "a.md")]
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
        keys = media.assign_keys({}, found)
        with tempfile.TemporaryDirectory() as d:
            media.write_pages(found, keys, Path(d))
            videos = (Path(d) / "videos.md").read_text(encoding="utf-8")
            posts = (Path(d) / "posts.md").read_text(encoding="utf-8")
        self.assertIn("## jblow-streams-2020-01-02-stream\n\nA stream\n\nhttps://www.youtube.com/watch?v=v1\n\nDate: 2020-01-02", videos)
        self.assertNotIn("## hn-", videos)
        self.assertIn("## hn-2015-10-08-primer-1\n\nPrimer", posts)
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
            (root / "jblow-talks" / "v1.jsonl").write_text(json.dumps(claim("v1")) + "\n" + '{"kind": "sem', encoding="utf-8")
            (root / "written" / "hn.jsonl").write_text(json.dumps(claim("hn:1", "written", "hacker-news")) + "\n\n", encoding="utf-8")
            (root / "rejects.jsonl").write_text(json.dumps(claim("bad")) + "\n", encoding="utf-8")
            (root / "x").mkdir()
            (root / "x" / "rejects.jsonl").write_text(json.dumps(claim("bad")) + "\n", encoding="utf-8")
            loaded = claim_files.load_claims(root, {"v1": "2018-02-05"})
        self.assertEqual([(c["category"], c["cite"]["source_id"], c["cite"]["date"]) for c in loaded],
                         [("jblow-talks", "v1", "2018-02-05"), ("written", "hn:1", None)])

    def test_no_dates_file_means_no_dates(self):
        with tempfile.TemporaryDirectory() as d:
            self.assertEqual(claim_files.load_dates(Path(d)), {})


if __name__ == "__main__":
    unittest.main()
