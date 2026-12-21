import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

from toolkit.repo import ROOT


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


if __name__ == "__main__":
    unittest.main()
