# Ours: tests tools/ci/wait_for_compiler.py.
import unittest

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


if __name__ == "__main__":
    unittest.main()
