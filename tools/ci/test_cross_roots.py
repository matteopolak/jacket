import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.repo import ROOT


@unittest.skipIf(os.name == "nt", "cross_roots.sh runs on Linux")
class CrossRoots(unittest.TestCase):
    def run_with(self, roots: Path, work: str) -> int:
        command = ["bash", str(ROOT / "tools/ci/cross_roots.sh"), str(roots), "runner", "triple"]
        return subprocess.run(command, cwd=work, env=dict(os.environ, JACKET="true"), capture_output=True).returncode

    def test_a_roots_file_that_names_nothing_fails(self):
        with tempfile.TemporaryDirectory() as work:
            roots = Path(work) / "roots.txt"
            self.assertNotEqual(self.run_with(roots, work), 0, "missing")
            roots.write_text("# nothing\n", encoding="utf-8")
            self.assertNotEqual(self.run_with(roots, work), 0, "only comments")
            roots.write_text("# one\n.\n", encoding="utf-8")
            self.assertEqual(self.run_with(roots, work), 0)

    def test_every_workflow_reads_roots_through_the_script(self):
        workflow = (ROOT / ".github/workflows/ci.yml").read_text(encoding="utf-8")
        self.assertNotIn("-roots.txt | while", workflow)


if __name__ == "__main__":
    unittest.main()
