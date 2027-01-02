"""Tests for `staged_files.py`, the staged-file list the pre-commit hook checks."""

import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).with_name("staged_files.py")


def git(repo: Path, *args: str) -> str:
    return subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false",
                           *args], cwd=repo, check=True, capture_output=True, text=True, encoding="utf-8").stdout


class MergeTests(unittest.TestCase):
    def test_a_merge_lists_only_files_that_differ_from_the_merged_branch(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp)
            git(repo, "init", "-q", "-b", "main")
            (repo / "base.jai").write_text("a :: 1;\n", encoding="utf-8")
            git(repo, "add", ".")
            git(repo, "commit", "-q", "--no-verify", "-m", "base")
            git(repo, "checkout", "-q", "-b", "feature")
            (repo / "mine.jai").write_text("m :: 1;\n", encoding="utf-8")
            (repo / "both.jai").write_text("b :: 1;\n", encoding="utf-8")
            git(repo, "add", ".")
            git(repo, "commit", "-q", "--no-verify", "-m", "feature")
            git(repo, "checkout", "-q", "main")
            (repo / "theirs.jai").write_text("t :: 1;\n", encoding="utf-8")
            (repo / "both.jai").write_text("b :: 2;\n", encoding="utf-8")
            git(repo, "add", ".")
            git(repo, "commit", "-q", "--no-verify", "-m", "main")
            git(repo, "checkout", "-q", "feature")
            subprocess.run(["git", "merge", "--no-commit", "-q", "main"], cwd=repo, capture_output=True)
            (repo / "both.jai").write_text("b :: 3;\n", encoding="utf-8")
            git(repo, "add", "both.jai")

            listed = subprocess.run([sys.executable, str(SCRIPT), "jai"], cwd=repo, check=True, capture_output=True,
                                    text=True, encoding="utf-8").stdout.split()
            # theirs.jai comes as main has it; both.jai is a resolved conflict.
            self.assertEqual(listed, ["both.jai"])

    def test_without_a_merge_every_staged_file_is_listed(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp)
            git(repo, "init", "-q", "-b", "main")
            (repo / "a.jai").write_text("a :: 1;\n", encoding="utf-8")
            (repo / "b.rs").write_text("", encoding="utf-8")
            git(repo, "add", ".")
            listed = subprocess.run([sys.executable, str(SCRIPT), "all-files"], cwd=repo, check=True, capture_output=True,
                                    text=True, encoding="utf-8").stdout.split()
            self.assertEqual(sorted(listed), ["a.jai", "b.rs"])

class KindTests(unittest.TestCase):
    def test_each_kind_lists_its_files(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp)
            git(repo, "init", "-q", "-b", "main")
            files = {"a.jai": "", "crates/x/src/lib.rs": "", "tools/other.rs": "", "run.sh": "",
                     "hook": "#!/bin/sh\n", "python": "#!/usr/bin/env python3\n", "late": "x\n#!/bin/sh\n"}
            for name, text in files.items():
                (repo / name).parent.mkdir(parents=True, exist_ok=True)
                (repo / name).write_text(text, encoding="utf-8")
            git(repo, "add", ".")

            def listed(kind):
                return subprocess.run([sys.executable, str(SCRIPT), kind], cwd=repo, check=True,
                                      capture_output=True, text=True, encoding="utf-8").stdout.split()

            self.assertEqual(listed("jai"), ["a.jai"])
            self.assertEqual(listed("rust"), ["crates/x/src/lib.rs"])
            self.assertEqual(listed("shell"), ["hook", "run.sh"])
            self.assertEqual(listed("shell-all"), ["hook", "run.sh"])
            self.assertEqual(listed("all"), ["a.jai", "crates/x/src/lib.rs"])
            self.assertEqual(listed("all-files"), sorted(files))


if __name__ == "__main__":
    unittest.main()
