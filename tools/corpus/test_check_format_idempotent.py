import os
import stat
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import check_format_idempotent as check

# A stand-in formatter: appends a line to a file named `drift.jai` on every run and leaves the rest alone.
FAKE = """#!/bin/sh
for f in $(find "$2" -name drift.jai); do echo "x" >> "$f"; done
exit 2
"""


class IdempotentTests(unittest.TestCase):
    def test_lists_only_the_files_the_second_run_changes(self):
        with tempfile.TemporaryDirectory() as tmp:
            source = Path(tmp) / "src"
            (source / "a").mkdir(parents=True)
            (source / "a" / "drift.jai").write_text("x :: 1;\n")
            (source / "stable.jai").write_text("y :: 2;\n")
            (source / "notes.txt").write_text("not jai\n")
            fake = Path(tmp) / "jaifmt"
            fake.write_text(FAKE)
            fake.chmod(fake.stat().st_mode | stat.S_IXUSR)
            count, unstable = check.unstable_files(fake, source)
            self.assertEqual(count, 2)
            self.assertEqual(unstable, [Path("a/drift.jai")])

    def test_an_empty_corpus_fails(self):
        with tempfile.TemporaryDirectory() as tmp:
            fake = Path(tmp) / "jaifmt"
            fake.write_text(FAKE)
            fake.chmod(fake.stat().st_mode | stat.S_IXUSR)
            argv = ["check", "--jaifmt", str(fake), "--upstream", tmp]
            with mock.patch.object(sys, "argv", argv), self.assertRaisesRegex(SystemExit, "no .jai file"):
                check.main()

    def test_symlinks_are_not_followed(self):
        with tempfile.TemporaryDirectory() as tmp:
            source = Path(tmp) / "src"
            source.mkdir()
            outside = Path(tmp) / "outside.jai"
            outside.write_text("z :: 3;\n")
            os.symlink(outside, source / "link.jai")
            self.assertEqual(check.copy_sources(source, Path(tmp) / "dest"), 0)


if __name__ == "__main__":
    unittest.main()
