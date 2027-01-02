"""Ours: the reviewed rpmalloc fixes are applied with git, which every checkout has; GNU `patch` is not
on a Windows PATH."""

import subprocess
import tempfile
import unittest
from pathlib import Path

from binding_providers.prepare_rpmalloc import apply_patch

PATCH = b"""--- a/value.c
+++ b/value.c
@@ -1,3 +1,3 @@
 int value(void) {
-    return 1;
+    return 2;
 }
"""


class ApplyPatchTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        # The real destination is a folder inside the checkout, where git would take the patch's
        # paths as the repository root's and skip them without an error.
        root = Path(temporary.name)
        subprocess.run(["git", "init", "--quiet", str(root)], check=True)
        self.destination = root / "build" / "source"
        self.destination.mkdir(parents=True)
        self.source = self.destination / "value.c"

    def test_applies_inside_a_repository_and_keeps_line_endings(self):
        self.source.write_bytes(b"int value(void) {\n    return 1;\n}\n")
        apply_patch(PATCH, self.destination)
        self.assertEqual(self.source.read_bytes(), b"int value(void) {\n    return 2;\n}\n")

    def test_applies_a_hunk_without_context(self):
        # Some of the reviewed fixes have none, which git refuses unless told to expect it.
        self.source.write_bytes(b"a\nb\n")
        apply_patch(b"--- a/value.c\n+++ b/value.c\n@@ -1,0 +2,1 @@\n+inserted\n", self.destination)
        self.assertEqual(self.source.read_bytes(), b"a\ninserted\nb\n")

    def test_context_that_differs_is_an_error(self):
        self.source.write_bytes(b"long value(void) {\n    return 1;\n}\n")
        with self.assertRaises(subprocess.CalledProcessError):
            apply_patch(PATCH, self.destination)
        self.assertEqual(self.source.read_bytes(), b"long value(void) {\n    return 1;\n}\n")


if __name__ == "__main__":
    unittest.main()
