"""discover_upstreams.py with the GitHub calls stubbed."""

import unittest
from datetime import datetime, timezone
from unittest import mock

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
}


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


def fake_gh(*args):
    return "[a](https://github.com/new/linked) [b](https://github.com/new/old.git) [gone](https://github.com/new/gone)"


class Discover(unittest.TestCase):
    def run_discover(self):
        with mock.patch.object(discover, "gh_json", fake_gh_json), mock.patch.object(discover, "gh", fake_gh), \
                mock.patch.object(discover.time, "sleep", lambda _s: None):
            return discover.discover(SINCE)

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
            names = discover.search_code(pause=pauses.append)
        self.assertEqual(names, {"new/incidental", "new/fork", LISTED})
        self.assertEqual(pauses, [discover.CODE_SEARCH_INTERVAL] * len(discover.CODE_SIZE_BUCKETS))

    def test_render(self):
        self.assertEqual(discover.render([]), "No new Jai repositories.\n")
        row = {"repository": "a/b", "stars": 0, "pushed": "2026-11-23", "jai_files": 3, "files": 7}
        self.assertIn("a/b", discover.render([row]))


if __name__ == "__main__":
    unittest.main()
