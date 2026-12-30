"""The Scheduled checks page of scheduled_report.py, on recorded data."""

import re
import tempfile
import unittest
from datetime import datetime, timezone
from pathlib import Path
from unittest import mock

import check_pin_updates as pins
from bindings import sources as header_sources
import scheduled_report as report
from toolkit import github
from toolkit.fake_github import paged
from toolkit.repo import ROOT

NOW = datetime(2026, 12, 7, 12, 17, tzinfo=timezone.utc)
FUZZ = report.Workflow("fuzz.yml", "fuzzing")
CORPUS = report.Workflow("upstream-corpus.yml", "upstream corpus")


def run(workflow, result, failed=()):
    return report.Run(workflow, result, "2026-12-07", f"https://example.test/{workflow.file}", tuple(failed))


class WorkflowTests(unittest.TestCase):
    def test_only_workflows_with_a_timer_are_listed(self):
        with tempfile.TemporaryDirectory() as d:
            Path(d, "a.yml").write_text("name: nightly\non:\n  schedule:\n    - cron: '0 0 * * *'\n", encoding="utf-8")
            Path(d, "b.yml").write_text("name: push only\non:\n  push:\n", encoding="utf-8")
            self.assertEqual(report.scheduled_workflows(Path(d)), [report.Workflow("a.yml", "nightly")])

    def test_the_report_workflow_follows_every_timer(self):
        text = (ROOT / ".github/workflows/scheduled-report.yml").read_text(encoding="utf-8")
        block = text.split("workflows:", 1)[1].split("types:", 1)[0]
        followed = re.findall(r"^\s+- (.+?)\s*$", block, re.MULTILINE)
        timers = [w.name for w in report.scheduled_workflows()]
        self.assertEqual(sorted(followed), sorted(timers))


class ResultTests(unittest.TestCase):
    def test_results_read_as_words(self):
        self.assertEqual(report.result_of({"status": "completed", "conclusion": "success"}), "passed")
        self.assertEqual(report.result_of({"status": "completed", "conclusion": "failure"}), "failed")
        self.assertEqual(report.result_of({"status": "in_progress", "conclusion": None}), "running")


class LatestRunTests(unittest.TestCase):
    def test_a_failed_job_past_the_first_page_is_named(self):
        jobs = [{"name": f"j{i}", "conclusion": "success"} for i in range(40)]
        jobs.append({"name": "last", "conclusion": "failure"})
        latest = {"id": 7, "status": "completed", "conclusion": "failure", "created_at": "2026-12-07T00:00:00Z",
                  "html_url": "https://example.test/7"}
        listed = paged(jobs)

        def answer(path):
            return {"workflow_runs": [latest]} if "/workflows/" in path else listed(path)

        with mock.patch.object(github, "get", side_effect=answer):
            self.assertEqual(report.latest_run("o/r", FUZZ).failed, ("last",))


class PageTests(unittest.TestCase):
    def test_failures_come_first_with_their_jobs(self):
        text = report.page([run(CORPUS, "passed"), run(FUZZ, "failed", ["group 5"])], [], [], NOW, "abcdef1234")
        rows = [line for line in text.splitlines() if line.startswith("| ") and "---" not in line][1:]
        self.assertTrue(rows[0].startswith("| fuzzing | failed |"))
        self.assertIn("group 5", rows[0])

    def test_long_job_lists_are_cut(self):
        text = report.page([run(FUZZ, "failed", [f"j{i}" for i in range(8)])], [], [], NOW, "abc")
        self.assertIn("j4 and 3 more", text)

    def test_pins_behind_are_listed_or_said_current(self):
        behind = [pins.Row("llvm", "31.4.1", "31.4.2", ".github/pins.json")]
        self.assertIn("| llvm | `31.4.1` | 31.4.2 |", report.page([], [], behind, NOW, "abc"))
        self.assertIn("Every pin is current.", report.page([], [], [], NOW, "abc"))

    def test_corpus_updates_list_repositories_with_changed_pinned_files(self):
        from corpus import corpus_updates as cu

        rows = [cu.Row("o/new", "1" * 40, "moved", "2" * 40, "main", "2026-12-01T00:00:00Z", 3, 2, ["a.jai"],
                       "https://example.test/compare"),
                cu.Row("o/same", "1" * 40, "current"),
                cu.Row("o/gone", "1" * 40, "missing")]
        text = report.page([], [], [], NOW, "abc", rows)
        self.assertIn("## Corpus updates", text)
        self.assertIn("| [o/new](https://github.com/o/new) | 3 | 2 | 2026-12-01 | [compare](https://example.test/compare) |", text)
        self.assertNotIn("o/same", text)
        self.assertIn("Deleted or private: o/gone.", text)
        self.assertNotIn("## Corpus updates", report.page([], [], [], NOW, "abc"))

    def test_new_repositories_are_listed_with_the_run_date_and_capped(self):
        rows = [{"repository": f"o/r{i}", "stars": i, "pushed": "2026-12-01", "jai_files": 30, "files": 40}
                for i in range(report.SHOWN_NEW + 3)]
        found = report.Discovery(datetime(2026, 12, 6, tzinfo=timezone.utc), rows)
        text = report.page([], [], [], NOW, "abc", discovery=found)
        self.assertIn("## New repositories", text)
        self.assertIn("run of 2026-12-06: 28 public Jai repositories", text)
        self.assertIn("| [o/r0](https://github.com/o/r0) | 0 | 2026-12-01 | 30 |", text)
        self.assertNotIn("o/r25)", text)
        self.assertIn("3 more:", text)
        self.assertIn("#adding-projects", text)
        self.assertNotIn("out of date", text)
        self.assertNotIn("## New repositories", report.page([], [], [], NOW, "abc"))

    def test_a_partial_discovery_is_said_on_the_page(self):
        partial = report.Discovery(datetime(2026, 12, 6, tzinfo=timezone.utc), [], True)
        self.assertIn("(partial: GitHub's rate limit ended the code search early)",
                      report.page([], [], [], NOW, "abc", discovery=partial))
        with tempfile.TemporaryDirectory() as d:
            saved = Path(d, "found.json")
            saved.write_text('{"generated": "2026-12-06T00:00:00Z", "partial": true, "repositories": []}', encoding="utf-8")
            self.assertTrue(report.load_discovery(saved).partial)

    def test_old_or_missing_discovery_is_said_on_the_page(self):
        old = report.Discovery(datetime(2026, 11, 1, tzinfo=timezone.utc), [])
        self.assertIn("(36 days ago, out of date)", report.page([], [], [], NOW, "abc", discovery=old))
        none = report.page([], [], [], NOW, "abc", discovery=report.load_discovery(None))
        self.assertIn("No discovery result yet", none)

    def test_a_saved_discovery_result_is_read_and_a_broken_one_is_no_result(self):
        with tempfile.TemporaryDirectory() as d:
            good, bad = Path(d, "g.json"), Path(d, "b.json")
            good.write_text('{"generated": "2026-12-08T06:23:00Z", "repositories": [{"repository": "o/r"}]}', encoding="utf-8")
            bad.write_text("not json", encoding="utf-8")
            self.assertEqual(report.load_discovery(good).repositories, [{"repository": "o/r"}])
            self.assertIsNone(report.load_discovery(bad).generated)
            self.assertIsNone(report.load_discovery(Path(d, "none.json")).generated)

    def test_a_workflow_that_never_ran_says_so(self):
        self.assertIn("| fuzzing | not run yet |", report.page([], [FUZZ], [], NOW, "abc"))


    def test_header_sources_that_are_behind_are_listed(self):
        row = header_sources.Row("sdl3", "release-3.4.18", "release-3.4.22", True)
        current = header_sources.Row("lz4", "v1.10.0", "v1.10.0", False)
        text = report.page([], [], [], NOW, "abc", headers=[row, current])
        self.assertIn("## Header sources", text)
        self.assertIn("| sdl3 | `release-3.4.18` | `release-3.4.22` |", text)
        self.assertNotIn("| lz4 |", text)
        self.assertIn("Every header source is current.", report.page([], [], [], NOW, "abc", headers=[current]))
        self.assertNotIn("## Header sources", report.page([], [], [], NOW, "abc"))


if __name__ == "__main__":
    unittest.main()
