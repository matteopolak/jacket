# Ours: tests tools/ci/wait_for_compiler.py.
import unittest
from unittest import mock

import wait_for_compiler


def job(name, status, conclusion=None):
    return {"name": name, "status": status, "conclusion": conclusion}


class Verdict(unittest.TestCase):
    def test_a_job_is_waited_for_until_it_completes(self):
        self.assertEqual(wait_for_compiler.verdict([], "build"), "waiting")
        self.assertEqual(wait_for_compiler.verdict([job("build", "queued")], "build"), "waiting")
        self.assertEqual(wait_for_compiler.verdict([job("build", "completed", "success")], "build"), "success")
        self.assertEqual(wait_for_compiler.verdict([job("build", "completed", "cancelled")], "build"), "failed")
        self.assertEqual(wait_for_compiler.verdict([job("other", "completed", "failure")], "build"), "waiting")

    def test_a_look_github_does_not_answer_is_not_a_failed_build(self):
        with mock.patch.object(wait_for_compiler, "gh", side_effect=ChildProcessError("gh api failed: HTTP 502")):
            self.assertEqual(wait_for_compiler.look("owner/repo", "1", "build"), "waiting")


if __name__ == "__main__":
    unittest.main()
