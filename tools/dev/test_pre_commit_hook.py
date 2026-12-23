import shutil
import subprocess
import tempfile
import unittest
from unittest import mock
from pathlib import Path

from toolkit.repo import ROOT
import dev


class MissingDevScript(unittest.TestCase):
    def test_the_hook_fails_when_the_checks_cannot_run(self):
        with tempfile.TemporaryDirectory() as scratch:
            repo = Path(scratch)
            subprocess.run(["git", "init", "-q", str(repo)], check=True)
            hook = repo / "pre-commit"
            shutil.copy(ROOT / ".githooks/pre-commit", hook)
            done = subprocess.run(["sh", str(hook)], cwd=repo, capture_output=True, text=True, encoding="utf-8")
            self.assertNotEqual(done.returncode, 0)
            self.assertIn("tools/dev/dev.py is missing", done.stderr)


class DeletionTests(unittest.TestCase):
    def test_a_commit_that_only_deletes_is_still_checked(self):
        with mock.patch.object(dev, "staged", return_value=[]), \
                mock.patch.object(dev, "deleted_files", return_value=["docs/a.md"]), \
                mock.patch.object(dev, "precommit_checks", return_value=1) as checks:
            self.assertEqual(dev.cmd_precommit(None), 1)
        checks.assert_called_once_with([], ["docs/a.md"])


if __name__ == "__main__":
    unittest.main()
