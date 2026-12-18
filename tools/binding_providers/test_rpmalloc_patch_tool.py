"""Ours: preparing rpmalloc without `patch` on PATH names the missing tool, not a bare file error."""

import os
import unittest
from unittest import mock

from binding_providers.prepare_rpmalloc import patch_command


class PatchToolTests(unittest.TestCase):
    def test_missing_patch_exits_with_an_install_hint(self):
        with mock.patch.dict(os.environ, {"PATH": ""}):
            with self.assertRaisesRegex(SystemExit, "patch is not on PATH: install GNU patch"):
                patch_command()

    def test_found_patch_applies_cleanly_and_without_fuzz(self):
        command = patch_command()
        self.assertEqual(command[1:], ["--batch", "--forward", "--fuzz=0", "-p1"])


if __name__ == "__main__":
    unittest.main()
