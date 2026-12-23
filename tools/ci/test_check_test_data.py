import unittest
import urllib.parse
from datetime import datetime, timezone

import check_test_data as check
from toolkit.test_data import Source, entries

NOW = datetime(2026, 12, 16, tzinfo=timezone.utc)
OLD = "a" * 40
NEW = "b" * 40


def api(path):
    if path.endswith("/r"):
        return {"default_branch": "main"}
    if "/commits?" in path:
        return [{"sha": NEW}]
    if "/releases" in path:
        return [
            {"tag_name": "v2.0.0", "published_at": "2026-01-01T00:00:00Z"},
            {"tag_name": "v3.0.0", "published_at": "2026-12-15T00:00:00Z"},
        ]
    if "/git/ref/tags/v2.0.0" in path:
        return {"object": {"type": "commit", "sha": NEW}}
    raise AssertionError(path)


class CheckTestData(unittest.TestCase):
    def test_a_branch_entry_follows_the_head(self):
        rows = check.behind({"x": Source("x", "MIT", repo="o/r", commit=OLD)}, NOW, api)
        self.assertEqual([(r.name, r.commit, r.tag) for r in rows], [("x", NEW, None)])

    def test_a_tagged_entry_skips_a_release_younger_than_14_days(self):
        entry = Source("x", "MIT", repo="o/r", commit=OLD, extra=(("tag", "v1.0.0"),))
        rows = check.behind({"x": entry}, NOW, api)
        self.assertEqual([(r.current, r.latest) for r in rows], [("v1.0.0", "v2.0.0")])

    def test_a_current_entry_and_a_url_entry_are_not_listed(self):
        table = {"x": Source("x", "MIT", repo="o/r", commit=NEW), "y": Source("y", "MIT", url="u", sha256="s")}
        self.assertEqual(check.behind(table, NOW, api), [])

    def test_an_entry_that_does_not_follow_is_not_listed(self):
        entry = Source("x", "MIT", repo="o/r", commit=OLD, extra=(("follow", False),))
        self.assertEqual(check.behind({"x": entry}, NOW, api), [])

    def test_a_pypi_entry_follows_the_newest_file_old_enough(self):
        def files(v, day):
            return [{"filename": f"w-{v}-py3-none-any.whl", "url": f"https://f/w-{v}-py3-none-any.whl", "upload_time_iso_8601": day, "digests": {"sha256": "c" * 64}}]
        project = {"releases": {"1.0": files("1.0", "2026-01-01T00:00:00Z"), "2.0": files("2.0", "2026-06-01T00:00:00Z"), "3.0": files("3.0", "2026-12-15T00:00:00Z")}}
        entry = Source("w", "BSD", url="https://f/w-1.0-py3-none-any.whl", sha256="b" * 64, extra=(("feed", "pypi:w"), ("version", "1.0")))
        rows = check.behind({"w": entry}, NOW, api, lambda name: project)
        self.assertEqual([(r.latest, r.url, r.sha256) for r in rows], [("2.0", "https://f/w-2.0-py3-none-any.whl", "c" * 64)])

    def test_a_tags_entry_stays_within_its_series(self):
        def tags(path):
            if "/tags" in path:
                return [{"name": "REL_16_9", "commit": {"sha": "1" * 40}}, {"name": "REL_17_3", "commit": {"sha": "2" * 40}}, {"name": "REL_17_2", "commit": {"sha": "3" * 40}}]
            return {"commit": {"committer": {"date": "2026-01-01T00:00:00Z"}}}
        extra = (("feed", "github-tags:o/r"), ("version", "17.2"), ("tag_pattern", "REL_(\\d+)_(\\d+)"), ("series", "17"))
        entry = Source("p", "PostgreSQL", url="https://f/postgresql-17.2.tar.bz2", sha256="b" * 64, extra=extra)
        rows = check.behind({"p": entry}, NOW, tags)
        self.assertEqual([(r.latest, r.url) for r in rows], [("17.3", "https://f/postgresql-17.3.tar.bz2")])

    def test_a_url_entry_without_a_feed_is_not_listed(self):
        entry = Source("u", "MIT", url="https://f/a-1.0.zip", sha256="b" * 64, extra=(("version", "1.0"),))
        self.assertEqual(check.behind({"u": entry}, NOW, api), [])

    def test_update_rewrites_a_url_entry(self):
        text = '[w]\nurl = "https://f/w-1.0.whl"\nsha256 = "' + "b" * 64 + '"\nversion = "1.0"\n'
        out = check.rewrite(text, [check.Row("w", "1.0", "2.0", "", None, "https://f/w-2.0.whl", "c" * 64, "2.0")])
        self.assertEqual(out, '[w]\nurl = "https://f/w-2.0.whl"\nsha256 = "' + "c" * 64 + '"\nversion = "2.0"\n')

    def test_update_rewrites_only_the_named_entry(self):
        text = f'[x]\nrepo = "o/r"\ncommit = "{OLD}"\ntag = "v1.0.0"\n\n[y]\ncommit = "{OLD}"\n'
        out = check.rewrite(text, [check.Row("x", "v1.0.0", "v2.0.0", NEW, "v2.0.0")])
        self.assertEqual(out, f'[x]\nrepo = "o/r"\ncommit = "{NEW}"\ntag = "v2.0.0"\n\n[y]\ncommit = "{OLD}"\n')


class PinnedAddresses(unittest.TestCase):
    def test_no_download_is_a_page_or_a_latest_address(self):
        # Its owner can edit either, which breaks the digest on every branch at once.
        for name, entry in entries().items():
            if entry.url:
                path = urllib.parse.urlsplit(entry.url).path.lower()
                self.assertFalse(path.endswith((".htm", ".html", ".php")) or "latest" in path.split("/"),
                                 f"[{name}] {entry.url}")
                # GitHub generates these on demand and does not promise their bytes: pin `repo` and `commit`.
                self.assertNotIn("/archive/refs/", path, f"[{name}] {entry.url}")


if __name__ == "__main__":
    unittest.main()
