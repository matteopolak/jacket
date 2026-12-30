# Ours: tests tools/ci/wait_for_compiler.py.
import unittest
from unittest import mock

import wait_for_compiler
from toolkit import github
from toolkit.fake_github import paged


def job(name, status, conclusion=None):
    return {"id": 9, "name": name, "status": status, "conclusion": conclusion}


class Verdict(unittest.TestCase):
    def test_a_job_is_waited_for_until_it_completes(self):
        self.assertEqual(wait_for_compiler.verdict(None), "waiting")
        self.assertEqual(wait_for_compiler.verdict(job("build", "queued")), "waiting")
        self.assertEqual(wait_for_compiler.verdict(job("build", "completed", "success")), "success")
        self.assertEqual(wait_for_compiler.verdict(job("build", "completed", "cancelled")), "failed")


class Look(unittest.TestCase):
    def look(self, answer, known=None):
        with mock.patch.object(github, "get", side_effect=answer):
            return wait_for_compiler.look("owner/repo", "1", "build", known)

    def test_the_job_is_found_by_its_name_on_any_page(self):
        build = job("build", "in_progress")
        others = [job(f"other {i}", "completed", "failure") for i in range(40)]
        self.assertEqual(self.look(paged([*others, build])), build)
        self.assertIsNone(self.look(paged(others)))

    def test_a_job_that_was_found_is_asked_for_alone(self):
        # Every leg asks again each 15 seconds, and all of them share the repository's hourly limit.
        asked, done = [], job("build", "completed", "success")
        self.assertEqual(self.look(lambda path: asked.append(path) or done, job("build", "queued")), done)
        self.assertEqual(asked, ["/repos/owner/repo/actions/jobs/9"])

    def test_a_look_github_does_not_answer_is_not_a_failed_build(self):
        down = github.LookupFailed("GitHub answered 502")
        self.assertIsNone(self.look(down))
        self.assertEqual(self.look(down, job("build", "queued")), job("build", "queued"))


if __name__ == "__main__":
    unittest.main()
