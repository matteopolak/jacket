import doctest
import json
import unittest

import corpus_updates as cu
from toolkit.github import LookupFailed

PIN = "1" * 40
HEAD = "2" * 40


def head(oid=HEAD, date="2026-12-01T00:00:00Z"):
    return {"branch": "main", "oid": oid, "date": date}


class DoctestTests(unittest.TestCase):
    def test_doctests(self):
        failed, _ = doctest.testmod(cu)
        self.assertEqual(failed, 0)


class SubmoduleTests(unittest.TestCase):
    def test_a_dependency_held_at_a_submodule_commit_is_not_a_moving_pin(self):
        pins = cu.pinned_revisions()
        self.assertTrue(set(cu.SUBMODULE_SOURCES).isdisjoint(pins))


class HeadTests(unittest.TestCase):
    def test_queries_are_batched_by_fifty(self):
        queries = []

        def ask(query):
            queries.append(query)
            return {"data": {}}

        repos = [f"o/r{i}" for i in range(120)]
        found = cu.heads(repos, ask)
        self.assertEqual(len(queries), 3)
        self.assertEqual(set(found), set(repos))
        self.assertTrue(all(v is None for v in found.values()))

    def test_other_errors_fail_the_lookup(self):
        with self.assertRaises(LookupFailed):
            cu.heads(["o/r"], lambda q: {"data": {}, "errors": [{"type": "RATE_LIMITED", "message": "slow"}]})

    def test_not_found_is_a_missing_repository(self):
        answer = {"data": {"r0": None}, "errors": [{"type": "NOT_FOUND", "path": ["r0"]}]}
        self.assertEqual(cu.heads(["o/r"], lambda q: answer), {"o/r": None})

    def test_an_empty_repository_has_no_head(self):
        answer = {"data": {"r0": {"defaultBranchRef": None}}}
        self.assertEqual(cu.heads(["o/r"], lambda q: answer), {"o/r": None})


class RowTests(unittest.TestCase):
    def test_a_repository_at_its_pin_is_current(self):
        row = cu.row_for("o/r", PIN, head(PIN), get=lambda p: self.fail("no compare needed"))
        self.assertEqual((row.state, row.behind), ("current", 0))

    def test_moved_counts_commits_and_pinned_files(self):
        files = [{"filename": "a.jai"}, {"filename": "logo.png"}, {"filename": "lib/x.dll"}]
        calls = []

        def get(path):
            calls.append(path)
            return {"ahead_by": 4, "files": files}

        row = cu.row_for("o/r", PIN, head(), get=get)
        self.assertEqual((row.state, row.behind), ("moved", 4))
        # the binary is not a pinned file
        self.assertEqual(row.files, ["a.jai", "logo.png"])
        self.assertEqual(row.changed_files, 2)
        self.assertEqual(row.compare_url, f"https://github.com/o/r/compare/{PIN[:12]}...{HEAD[:12]}")
        self.assertIn(f"{PIN}...{HEAD}", calls[0])

    def test_only_unpinned_changes_are_not_a_pinned_change(self):
        row = cu.row_for("o/r", PIN, head(), get=lambda p: {"ahead_by": 1, "files": [{"filename": "x.dll"}]})
        self.assertEqual((row.state, row.changed_files, row.pinned_changed), ("moved", 0, False))

    def test_a_failed_compare_is_unknown_and_counts_as_changed(self):
        def get(path):
            raise LookupFailed("GitHub has no compare")

        row = cu.row_for("o/r", PIN, head(), get=get)
        self.assertEqual(row.state, "unknown")
        self.assertTrue(row.pinned_changed)

    def test_pages_are_read_until_a_short_one(self):
        pages = {1: [{"filename": f"f{i}.jai"} for i in range(100)], 2: [{"filename": "last.jai"}]}
        ahead, paths = cu.compare(
            "o/r", PIN, HEAD, get=lambda p: {"ahead_by": 7, "files": pages[int(p.split("&page=")[1])]})
        self.assertEqual((ahead, len(paths)), (7, 101))


class StatusTests(unittest.TestCase):
    def test_rows_put_the_newest_change_first_and_summarize(self):
        repos = {"o/old": PIN, "o/new": PIN, "o/same": PIN, "o/gone": PIN}

        def node(oid, date):
            return {"defaultBranchRef": {"name": "main", "target": {"oid": oid, "committedDate": date}}}

        def ask(query):
            data = {"r0": node(HEAD, "2026-01-01T00:00:00Z"), "r1": node(HEAD, "2026-12-01T00:00:00Z"),
                    "r2": node(PIN, "2026-01-01T00:00:00Z"), "r3": None}
            return {"data": data, "errors": [{"type": "NOT_FOUND"}]}

        rows = cu.status(repos, ask, lambda p: {"ahead_by": 1, "files": [{"filename": "a.jai"}]})
        self.assertEqual([r.repository for r in rows], ["o/new", "o/old", "o/same", "o/gone"])
        self.assertEqual(cu.summary(rows), "4 followed repositories: 2 moved, 2 with changed pinned files, 1 missing")
        self.assertEqual(cu.summary(rows, held=6)[:70], "4 followed repositories (6 more held at a consumer's submodule commit)")
        self.assertIn("o/new", cu.table(rows))
        json.dumps([r.__dict__ for r in rows])


class PinTests(unittest.TestCase):
    def test_followed_and_held_repositories_add_up_to_the_manifest(self):
        projects = json.loads(cu.MANIFEST.read_text(encoding="utf-8"))["projects"]
        live = [p for p in projects if p.get("selection") != "stale-excluded"]
        self.assertEqual(len(cu.pinned_revisions()) + cu.held_count(), len(live))
        self.assertTrue(cu.held_count())

    def test_the_real_manifest_is_readable(self):
        pins = cu.pinned_revisions()
        self.assertTrue(pins)
        self.assertTrue(all(len(v) == 40 for v in pins.values()))


class CaseTests(unittest.TestCase):
    def test_outcome_changes(self):
        self.assertEqual(cu.outcome_changes({"a": "pass"}, {"a": "fail", "n": "fail"}), (["a", "n"], []))

    def test_the_real_cases_find_a_pinned_repository(self):
        from corpus import select_upstream_cases as sel

        cases = sel.load()
        repo = sel.repositories(cases[:1])[0]
        self.assertTrue(cu.covering_cases([repo], cases))

    def test_the_sweep_runs_a_program_with_the_cases_in_its_environment(self):
        import tempfile
        from pathlib import Path
        from unittest import mock

        with tempfile.TemporaryDirectory() as folder, mock.patch.object(cu, "output_dir", return_value=Path(folder)), \
                mock.patch.object(cu.subprocess, "run") as run:
            Path(folder, "before.json").write_text("[]", encoding="utf-8")
            run.side_effect = lambda *a, **k: Path(folder, "before.json").write_text("[]", encoding="utf-8")
            cu.run_sweep("jaic", [{"id": "a"}], "before")
        args, kwargs = run.call_args
        self.assertEqual(args[0][0], "python3")
        self.assertEqual(kwargs["env"]["JAIC_UPSTREAM_CASES"], str(Path(folder, "cases.json")))


if __name__ == "__main__":
    unittest.main()
