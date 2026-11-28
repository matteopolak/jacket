"""The pre-commit hook builds only into a target directory of its own."""
import contextlib
import io
import unittest
from pathlib import Path
from unittest.mock import patch

import dev


class HookTargetTests(unittest.TestCase):
    def need_cargo(self, own: bool, *steps: str) -> tuple[list[bool], dev.Hook, str]:
        err = io.StringIO()
        with patch.object(dev, "cargo_target_dir_is_own", return_value=own), \
                patch.object(dev, "cargo_target_dir", return_value=Path("/scratch/targets/default")), \
                patch("shutil.which", return_value="/usr/bin/cargo"), \
                patch.dict("os.environ", {"JACKET_HOOKS_NO_CARGO": ""}), \
                contextlib.redirect_stderr(err):
            hook = dev.Hook(Path("/nowhere"))
            return [hook.need_cargo(step) for step in steps], hook, err.getvalue()

    def test_a_shared_target_fails_with_a_hint(self):
        ok, hook, err = self.need_cargo(False, "build jaic")
        self.assertEqual(ok, [False])
        self.assertTrue(hook.failed)
        self.assertIn("set CARGO_TARGET_DIR", err)
        self.assertIn("/scratch/targets/default", err)
        self.assertEqual(hook.fixes, ["export CARGO_TARGET_DIR=<a directory for this job>, then commit again"])

    def test_a_target_of_its_own_is_used(self):
        ok, hook, _ = self.need_cargo(True, "build jaic")
        self.assertEqual(ok, [True])
        self.assertFalse(hook.failed)

    def test_the_failure_is_reported_once(self):
        ok, hook, _ = self.need_cargo(False, "build jaic", "build jailint")
        self.assertEqual(ok, [False, False])
        self.assertEqual(len(hook.fixes), 1)


if __name__ == "__main__":
    unittest.main()
