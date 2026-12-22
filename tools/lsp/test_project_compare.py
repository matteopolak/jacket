"""The whole-project language-server comparison: what counts as a disagreement."""
import os
import signal
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from pathlib import Path

from lsp import project_compare as pc
from toolkit.repo import ROOT


def run(jaic=(), lsp=(), status="ok", jaic_status="ok"):
    def errors(items):
        return [{"file": f, "line": n, "message": m} for f, n, m in items]

    return {"jaic": {"status": jaic_status, "errors": errors(jaic)}, "lsp": {"status": status, "errors": errors(lsp)},
            "diff": pc.disagreements(errors(jaic), errors(lsp), ["/p/a.jai", "/p/b.jai"]) if status == "ok" else {}}


class DisagreementTests(unittest.TestCase):
    def test_an_error_only_the_server_shows_is_found_in_a_program_the_compiler_accepts(self):
        diff = run(lsp=[("/p/a.jai", 4, "x")])["diff"]
        self.assertEqual(diff["lsp_only"], [("/p/a.jai", 4)])
        self.assertEqual(diff["jaic_only"], [])

    def test_an_error_only_the_compiler_shows_is_found(self):
        diff = run(jaic=[("/p/b.jai", 9, "x")])["diff"]
        self.assertEqual(diff["jaic_only"], [("/p/b.jai", 9)])

    def test_the_same_error_on_both_sides_agrees(self):
        diff = run(jaic=[("/p/a.jai", 4, "x")], lsp=[("/p/a.jai", 4, "y")])["diff"]
        self.assertEqual(diff, {"lsp_only": [], "jaic_only": []})

    def test_errors_outside_the_program_are_not_compared(self):
        diff = pc.disagreements([], [{"file": "/elsewhere.jai", "line": 1, "message": ""}], ["/p/a.jai"])
        self.assertEqual(diff["lsp_only"], [])

    def test_extra_server_errors_are_fine_when_the_compiler_reports_one(self):
        # `jaic -check` stops at the type checker's first error; the server goes on.
        diff = run(jaic=[("/p/a.jai", 4, "x")], lsp=[("/p/a.jai", 4, "x"), ("/p/b.jai", 8, "y")])["diff"]
        self.assertEqual(diff, {"lsp_only": [], "jaic_only": []})

    def test_a_compiler_error_missing_from_the_server_is_found_even_beside_others(self):
        diff = run(jaic=[("/p/a.jai", 4, "x")], lsp=[("/p/b.jai", 8, "y")])["diff"]
        self.assertEqual(diff["jaic_only"], [("/p/a.jai", 4)])


class FindingTests(unittest.TestCase):
    def result(self, *runs):
        return {"entry": "p/main.jai", "runs": list(runs)}

    def kinds(self, *runs):
        return sorted(f["kind"] for f in pc.findings(self.result(*runs), None))

    def test_identical_clean_runs_have_no_findings(self):
        self.assertEqual(self.kinds(run(), run(), run()), [])

    def test_runs_that_differ_are_unstable(self):
        self.assertEqual(self.kinds(run(), run(lsp=[("/p/a.jai", 3, "x")], jaic=[("/p/a.jai", 3, "x")])), ["unstable"])

    def test_a_compiler_that_did_not_run_is_a_finding_not_a_disagreement(self):
        broken = run(jaic_status="crash")
        broken["jaic"]["tail"] = "cannot open shared object"
        self.assertEqual(self.kinds(broken), ["jaic-crash"])

    def test_a_hang_and_a_crash_are_findings(self):
        self.assertEqual(self.kinds(run(status="timeout")), ["hang"])
        self.assertEqual(self.kinds(run(status="crash")), ["crash"])
        self.assertEqual(self.kinds(run(status="memory")), ["memory"])

    def test_a_disagreement_repeated_in_every_run_is_one_finding(self):
        same = run(lsp=[("/p/a.jai", 4, "x")])
        self.assertEqual(self.kinds(same, same, same), ["lsp-only"])


class Server:
    """What `wait_until_checked` reads of the client."""

    def __init__(self, *checking):
        self.condition = threading.Condition()
        self.closed = False
        self.notifications = []
        for state in checking:
            self.say(state)

    def say(self, checking):
        with self.condition:
            self.notifications.append((0, {"method": "jai/programs", "params": {"checking": checking}}))
            self.condition.notify_all()

    def check_memory(self):
        pass


class CheckedTests(unittest.TestCase):
    def test_a_server_still_checking_is_waited_for(self):
        server = Server(False, True)
        finish = threading.Timer(0.05, server.say, [False])
        finish.start()
        self.addCleanup(finish.cancel)
        pc.wait_until_checked(server, time.monotonic() + 60)
        self.assertEqual(pc.checking_states(server), [False, True, False])

    def test_a_server_that_said_nothing_has_not_finished(self):
        with self.assertRaises(pc.Timeout):
            pc.wait_until_checked(Server(), time.monotonic())


class SettleTests(unittest.TestCase):
    def test_an_idle_said_before_the_opened_file_was_read_is_not_believed(self):
        # The server said it was idle, then reads the `didOpen`: its next word of that comes between two answers.
        server = Server(False)
        asked, finished = [], threading.Event()

        def finish():
            finished.set()
            server.say(False)

        later = threading.Timer(0.05, finish)
        self.addCleanup(later.cancel)

        def ask(method, params):
            asked.append(method)
            if len(asked) == 2:
                server.say(True)
                later.start()
            return {"result": {}}

        pc.settle_server(server, ask, time.monotonic() + 60)
        self.assertTrue(finished.is_set())


class PullTests(unittest.TestCase):
    def pull(self, *answers):
        replies = iter(answers)
        return pc.pull(lambda method, params: next(replies), "workspace/diagnostic", {}, time.monotonic() + 60,
                       pause=lambda seconds: None)

    def test_a_cancelled_pull_is_asked_again(self):
        cancelled = {"error": {"code": -32802, "message": "later", "data": {"retriggerRequest": True}}}
        self.assertEqual(self.pull(cancelled, cancelled, {"result": {"items": [1]}}), {"items": [1]})

    def test_a_failed_pull_is_not_a_report_without_errors(self):
        for error in ({"code": -32603, "message": "broke"},
                      {"code": -32802, "message": "gave up", "data": {"retriggerRequest": False}}):
            with self.assertRaisesRegex(pc.Refused, error["message"]):
                self.pull({"error": error})


class ParsingTests(unittest.TestCase):
    def test_compiler_errors_are_read_with_their_lines(self):
        text = "/p/a.jai:3:7: error[check]: nope\n/p/a.jai:5:1: warning: hm\nb.jai:2:1: error: other\n    code\n"
        errors = pc.parse_errors(text, Path("/p"))
        self.assertEqual([(e["file"], e["line"]) for e in errors], [("/p/a.jai", 3), ("/p/b.jai", 2)])

    def test_only_import_arguments_can_be_described_to_the_server(self):
        self.assertEqual(pc.import_dirs(["-I", "../.."]), ["../.."])
        self.assertIsNone(pc.import_dirs(["-os", "windows"]))

    def test_entries_come_from_the_project_table(self):
        self.assertEqual(pc.toml_entries('[project]\nentry = "a.jai"\n'), ["a.jai"])
        self.assertEqual(pc.toml_entries('[lint]\nentry = ["a.jai"]\n'), [])


class ManifestProjectTests(unittest.TestCase):
    def test_the_compiler_is_given_the_manifest_import_path(self):
        with tempfile.TemporaryDirectory() as d:
            folder = Path(d)
            (folder / "main.jai").write_text("main :: () {}\n", encoding="utf-8")
            (folder / "jacket.toml").write_text('[project]\nentry = ["main.jai"]\nimport-path = ["../lib"]\n', encoding="utf-8")
            [project] = pc.toml_projects(folder, "repo")
            self.assertEqual(project.imports, [(folder / "../lib").resolve()])


class SettingsTests(unittest.TestCase):
    def project(self, toml):
        folder = Path(tempfile.mkdtemp()) / "proj"
        folder.mkdir()
        self.addCleanup(lambda: __import__("shutil").rmtree(folder.parent))
        if toml is not None:
            (folder / "jacket.toml").write_text(toml, encoding="utf-8")
        (folder / "main.jai").write_text("", encoding="utf-8")
        return pc.Project("p", "repo", folder, folder / "main.jai", imports=[Path("/m")])

    def test_a_folder_without_a_project_table_gets_the_entry_and_import_folders(self):
        project = self.project("[lint]\nmax-complexity = 5\n")
        location, text = pc.settings_text(project)
        self.assertEqual(location, project.root.resolve() / "jacket.toml")
        self.assertIn("[lint]", text)
        self.assertIn('entry = ["main.jai"]', text)
        self.assertIn('import-path = ["/m"]', text)

    def test_the_settings_go_where_the_server_finds_the_nearest_manifest(self):
        project = self.project(None)
        (project.root.parent / "jacket.toml").write_text("[lint]\nmax-complexity = 5\n", encoding="utf-8")
        self.addCleanup((project.root.parent / "jacket.toml").unlink)
        location, text = pc.settings_text(project)
        self.assertEqual(location, project.root.resolve().parent / "jacket.toml")
        self.assertIn("[lint]", text)
        self.assertIn(f'entry = ["{project.root.name}/main.jai"]', text)

    def test_a_folder_whose_manifest_names_an_entry_is_left_alone(self):
        self.assertIsNone(pc.settings_text(self.project('[project]\nentry = ["main.jai"]\n')))


class StressTests(unittest.TestCase):
    def test_the_stress_processes_end_when_the_comparison_is_killed(self):
        code = ("import sys, time; sys.path.insert(0, sys.argv[1]); from lsp import project_compare as pc\n"
                "print(*(h.pid for h in pc.start_stress(2)), flush=True); time.sleep(600)")
        parent = subprocess.Popen([sys.executable, "-c", code, str(ROOT / "tools")],
                                  stdout=subprocess.PIPE, text=True, encoding="utf-8")
        pids = [int(pid) for pid in parent.stdout.readline().split()]
        self.assertEqual(len(pids), 2)
        try:
            parent.kill()
            # The stress processes inherit this pipe: it ends only once they have ended too.
            parent.communicate(timeout=60)
        except subprocess.TimeoutExpired:
            for pid in pids:
                os.kill(pid, signal.SIGTERM)
            parent.communicate()
            self.fail("the stress processes outlived the comparison")


if __name__ == "__main__":
    unittest.main()
