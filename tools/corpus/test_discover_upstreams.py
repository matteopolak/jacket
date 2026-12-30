"""discover_upstreams.py with the GitHub calls stubbed."""

import contextlib
import io
import json
import tarfile
import tempfile
import unittest
from pathlib import Path
from collections import Counter
from datetime import datetime, timezone
from unittest import mock
from urllib.parse import unquote

import discover_upstreams as discover

SINCE = datetime(2026, 11, 1, tzinfo=timezone.utc)
LISTED = "focus-editor/focus"


def tree(jai: int, other: int, truncated: bool = False) -> dict:
    paths = [f"s{i}.jai" for i in range(jai)] + [f"f{i}.txt" for i in range(other)]
    return {"truncated": truncated, "tree": [{"path": p, "type": "blob"} for p in paths] + [{"path": "d", "type": "tree"}]}


REPOS = {
    "new/small": {"stargazers_count": 0, "pushed_at": "2026-11-20T10:00:00Z", "fork": False, "default_branch": "main"},
    "new/old": {"stargazers_count": 1, "pushed_at": "2026-05-01T10:00:00Z", "fork": False, "default_branch": "main"},
    "new/fork": {"stargazers_count": 1, "pushed_at": "2026-11-20T10:00:00Z", "fork": True, "default_branch": "main"},
    "new/incidental": {"stargazers_count": 2, "pushed_at": "2026-11-21T10:00:00Z", "fork": False, "default_branch": "main"},
    "new/huge": {"stargazers_count": 9, "pushed_at": "2026-11-22T10:00:00Z", "fork": False, "default_branch": "main"},
    "new/linked": {"stargazers_count": 0, "pushed_at": "2026-11-23T10:00:00Z", "fork": False, "default_branch": "dev"},
    LISTED: {"stargazers_count": 90, "pushed_at": "2026-11-23T10:00:00Z", "fork": False, "default_branch": "main"},
}
TREES = {
    "new/small": tree(3, 4),
    "new/incidental": tree(2, 30),
    "new/huge": tree(40, 1600),
    "new/linked": tree(25, 200),
    LISTED: tree(10, 0),
    "new/names-jaic": tree(5, 1),
    "new/has-toml": tree(5, 1),
    "ctzcs/new": tree(5, 1),
}
TREES["new/has-toml"]["tree"].append({"path": "game/jacket.toml", "type": "blob"})
for _name in ("new/names-jaic", "new/has-toml", "ctzcs/new"):
    REPOS[_name] = REPOS["new/small"]


def fake_gh_json(*args):
    if args[:2] == ("search", "repos"):
        if args[3] == "--stars=0..4":
            return [
                {"fullName": "new/small", "stargazersCount": 0, "pushedAt": "2026-11-20T10:00:00Z", "isFork": False},
                {"fullName": LISTED, "stargazersCount": 0, "pushedAt": "2026-11-20T10:00:00Z", "isFork": False},
            ]
        return [{"fullName": "new/huge", "stargazersCount": 9, "pushedAt": "2026-11-22T10:00:00Z", "isFork": False}]
    if args[0] == "api" and args[1].startswith("search/code?"):
        return {"items": [{"repository": {"full_name": n}} for n in ("new/incidental", "new/fork", LISTED)]}
    path = args[1]
    if "/git/trees/" in path:
        name = path.split("/git/trees/")[0].removeprefix("repos/")
        return TREES[name]
    name = path.removeprefix("repos/")
    if name not in REPOS:
        raise discover.GhError("not found")
    return REPOS[name]


def fake_fetch_to(url, path):
    """The archive of a repository: one Jai file, which names jaic in `new/names-jaic`."""
    owner, repo = url.removeprefix("https://codeload.github.com/").split("/")[:2]
    text = b"// built with jaic\n" if repo == "names-jaic" else b"// jaicompiler\n"
    with tarfile.open(path, "w:gz") as tar:
        entry = tarfile.TarInfo(f"{repo}-main/src/main.jai")
        entry.size = len(text)
        tar.addfile(tarfile.TarInfo(f"{repo}-main"))
        tar.addfile(entry, io.BytesIO(text))


@contextlib.contextmanager
def github(gh):
    """GitHub answering from the tables above, `gh` standing for the command itself."""
    with mock.patch.object(discover, "gh_json", fake_gh_json), mock.patch.object(discover, "gh", gh), \
            mock.patch.object(discover.download, "fetch_to", fake_fetch_to), \
            mock.patch.object(discover.time, "sleep", lambda _s: None):
        yield


def fake_gh(*args):
    return "[a](https://github.com/new/linked) [b](https://github.com/new/old.git) [gone](https://github.com/new/gone)"


class Discover(unittest.TestCase):
    def run_discover(self):
        with github(fake_gh):
            return discover.discover(SINCE)[0]

    def test_substance_rule(self):
        self.assertTrue(discover.has_substance(3, 15))
        self.assertTrue(discover.has_substance(20, 1000))
        self.assertFalse(discover.has_substance(2, 30))
        self.assertFalse(discover.has_substance(300, 1500))
        self.assertFalse(discover.has_substance(0, 0))

    def test_only_new_recent_repositories_with_substance_remain(self):
        found = self.run_discover()
        self.assertEqual([row["repository"] for row in found], ["new/linked", "new/small"])
        self.assertEqual(found[0], {"repository": "new/linked", "stars": 0, "pushed": "2026-11-23", "jai_files": 25, "files": 225})

    def test_repositories_that_used_jacket_are_never_offered(self):
        linked = " ".join(f"https://github.com/{n}" for n in ("new/names-jaic", "new/has-toml", "ctzcs/new", "new/linked"))
        with github(lambda *a: linked):
            found = [row["repository"] for row in discover.discover(SINCE)[0]]
        self.assertEqual(found, ["new/linked", "new/small"])

    def test_listed_repositories_are_known_in_any_case(self):
        known = discover.known_repositories()
        self.assertIn(LISTED, known)
        self.assertIn("matteopolak/jacket", known)

    def test_links_are_read_from_the_list(self):
        with mock.patch.object(discover, "gh", fake_gh), \
                mock.patch.object(discover.time, "sleep", lambda _s: None):
            self.assertEqual(discover.awesome_links(), {"new/linked", "new/old", "new/gone"})

    def test_code_search_pages_are_paced(self):
        pauses = []
        with mock.patch.object(discover, "gh_json", fake_gh_json):
            names, complete = discover.search_code(pause=pauses.append)
        self.assertEqual(names, {"new/incidental", "new/fork", LISTED})
        self.assertTrue(complete)
        self.assertEqual(pauses, [discover.CODE_SEARCH_INTERVAL] * len(discover.CODE_SIZE_BUCKETS))

    def test_a_stated_rate_limit_is_waited_out(self):
        pauses, calls = [], []

        def limited(*args):
            calls.append(args)
            if len(calls) == 1:
                raise discover.GhError("gh api search/code failed: gh: try again in 717.7s (HTTP 429)")
            return fake_gh_json(*args)

        with mock.patch.object(discover, "gh_json", limited):
            names, complete = discover.search_code(pause=pauses.append)
        self.assertTrue(complete)
        self.assertEqual(names, {"new/incidental", "new/fork", LISTED})
        self.assertEqual(pauses[0], 717.7)
        self.assertEqual(calls[0], calls[1])

    def test_a_wait_past_the_budget_ends_the_search_with_what_was_found(self):
        pages = []

        def limited(*args):
            pages.append(args)
            if len(pages) == 2:
                raise discover.GhError("gh: try again in 717s (HTTP 429)")
            return {"items": [{"repository": {"full_name": f"new/r{i}"}} for i in range(100)]}

        pauses = []
        with mock.patch.object(discover, "gh_json", limited):
            names, complete = discover.search_code(pause=pauses.append, budget=600)
        self.assertFalse(complete)
        self.assertEqual(len(names), 100)
        self.assertNotIn(717.0, pauses)

    def test_waits_add_up_to_the_budget(self):
        def limited(*args):
            raise discover.GhError("gh: HTTP 429 secondary rate limit")

        pauses = []
        with mock.patch.object(discover, "gh_json", limited):
            names, complete = discover.search_code(pause=pauses.append, budget=150)
        self.assertEqual((names, complete), (set(), False))
        self.assertEqual(pauses, [60.0, 60.0])

    def test_other_failures_are_not_retried(self):
        with mock.patch.object(discover, "gh_json", mock.Mock(side_effect=discover.GhError("HTTP 500"))):
            with self.assertRaises(discover.GhError):
                discover.search_code(pause=lambda _s: None)

    def test_a_bucket_ends_at_a_page_with_nothing_new(self):
        queries = []

        def same(*args):
            queries.append(args[1])
            return {"items": [{"repository": {"full_name": f"new/r{i}"}} for i in range(100)]}

        with mock.patch.object(discover, "gh_json", same):
            names, complete = discover.search_code(pause=lambda _s: None)
        self.assertTrue(complete)
        self.assertEqual(len(names), 100)
        self.assertEqual(len(queries), len(discover.CODE_SIZE_BUCKETS) + 1)

    def test_the_largest_repositories_are_left_out_of_the_next_buckets(self):
        queries = []

        def pages(*args):
            queries.append(unquote(args[1]).split("&")[0])
            return {"items": [{"repository": {"full_name": n}} for n in ("new/large",) * 40 + ("new/small",)]}

        with mock.patch.object(discover, "gh_json", pages):
            names, _complete = discover.search_code(pause=lambda _s: None)
        self.assertEqual(names, {"new/large", "new/small"})
        self.assertTrue(queries[0].endswith(f"size:<300 -repo:{discover.exclusions.TRACKER}"))
        self.assertIn(" -repo:new/large -repo:", queries[1])

    def test_a_query_holds_as_many_repositories_as_github_takes(self):
        query = discover.bucket_query("<300", Counter({f"owner-{i}/repository": 100 - i for i in range(100)}))
        self.assertLessEqual(len(query), discover.MAX_QUERY)
        self.assertGreater(len(query), discover.MAX_QUERY - 40)
        self.assertIn(" -repo:owner-0/repository -repo:owner-1/repository ", query)

    def test_a_bucket_asks_for_a_few_pages(self):
        queries = []

        def new_every_time(*args):
            queries.append(args[1])
            return {"items": [{"repository": {"full_name": f"new/r{len(queries)}-{i}"}} for i in range(100)]}

        with mock.patch.object(discover, "gh_json", new_every_time):
            discover.search_code(pause=lambda _s: None)
        self.assertEqual(len(queries), discover.BUCKET_PAGES * len(discover.CODE_SIZE_BUCKETS))

    def test_rate_limit_waits(self):
        self.assertEqual(discover.rate_limit_wait("gh: try again in 717.724824118s (HTTP 429)"), 717.724824118)
        self.assertEqual(discover.rate_limit_wait("HTTP 403: You have exceeded a secondary rate limit"), 60.0)
        self.assertEqual(discover.rate_limit_wait("HTTP 403 retry-after: 30"), 30.0)
        self.assertIsNone(discover.rate_limit_wait("HTTP 404 not found"))

    def test_render(self):
        self.assertEqual(discover.render([]), "No new Jai repositories.\n")
        row = {"repository": "a/b", "stars": 0, "pushed": "2026-11-23", "jai_files": 3, "files": 7}
        self.assertIn("a/b", discover.render([row]))

    def test_render_a_saved_result_needs_no_search(self):
        row = {"repository": "a/b", "stars": 0, "pushed": "2026-11-23", "jai_files": 3, "files": 7}
        with tempfile.TemporaryDirectory() as scratch:
            saved = Path(scratch) / "found.json"
            saved.write_text(json.dumps({"partial": False, "repositories": [row]}), encoding="utf-8")
            out = io.StringIO()
            with mock.patch.object(discover, "discover", side_effect=AssertionError("searched")), contextlib.redirect_stdout(out):
                self.assertEqual(discover.main(["--render", str(saved)]), 0)
        self.assertEqual(out.getvalue(), discover.render([row]))


if __name__ == "__main__":
    unittest.main()
