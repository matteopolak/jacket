"""The pre-commit hook lints with this checkout's jailint or not at all."""
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import dev


class HookJailintTests(unittest.TestCase):
    def pick(self, *, builds: bool, fresh: bool = False, existing: bool = True) -> tuple[str | None, bool]:
        with tempfile.TemporaryDirectory() as tmp:
            binary = Path(tmp) / "jailint"
            if existing:
                binary.write_text("")
                if not fresh:
                    os.utime(binary, (0, 0))
            hook = dev.Hook(Path(tmp))
            with patch.object(dev, "cargo_binary", return_value=binary), \
                    patch.object(dev, "run_captured", return_value=(0 if builds else 101, "error: no")), \
                    patch.object(dev, "stale", side_effect=lambda path, *_: not fresh), \
                    patch.object(dev, "hook_warn"), \
                    patch.object(dev, "cargo_target_dir_is_own", return_value=True), \
                    patch("shutil.which", side_effect=lambda name: "/opt/bin/" + name):
                found = dev.hook_jailint(hook)
            return (None if found is None else ("ours" if found == str(binary) else found)), hook.failed

    def test_uses_the_build_from_this_checkout(self):
        self.assertEqual(self.pick(builds=True), ("ours", False))

    def test_a_failed_build_fails_the_hook_instead_of_using_another_jailint(self):
        self.assertEqual(self.pick(builds=False, fresh=False), (None, True))

    def test_never_falls_back_to_an_installed_jailint(self):
        with patch.dict(os.environ, {"JAI_HOOK_NO_BUILD": "1"}):
            self.assertEqual(self.pick(builds=False, existing=False), (None, False))
            self.assertEqual(self.pick(builds=False, fresh=False), (None, False))
            self.assertEqual(self.pick(builds=False, fresh=True), ("ours", False))

    def test_a_build_that_never_finishes_fails_instead_of_hanging(self):
        status, output = dev.run_captured([sys.executable, "-c", "import time; time.sleep(30)"], timeout=0.2)
        self.assertEqual(status, 124)
        self.assertIn("still running", output)


class NegativeFixtureTests(unittest.TestCase):
    def fixture(self, text: str, name: str = "a.jai") -> bool:
        with tempfile.TemporaryDirectory() as tmp:
            (Path(tmp) / name).parent.mkdir(parents=True, exist_ok=True)
            (Path(tmp) / name).write_text(text)
            with patch.object(dev, "ROOT", Path(tmp)):
                return dev.negative_fixture(name)

    def test_a_negative_note_in_the_header_marks_a_fixture(self):
        for note in ("compile_fail", 'compile_fail("text")', "should_fail", "xfail(\"later\")"):
            self.assertTrue(self.fixture(f"// test: {note}\nmain :: () {{}}\n"), note)
            self.assertTrue(self.fixture(f"// a note\n// test: timeout(5) {note}\n\nmain :: () {{}}\n"), note)

    def test_other_files_are_not_fixtures(self):
        self.assertFalse(self.fixture("// test: timeout(5)\nmain :: () {}\n"))
        self.assertFalse(self.fixture("main :: () {}\n// test: compile_fail\n"))

    def test_the_compile_fail_folder_holds_fixtures(self):
        self.assertTrue(self.fixture("main :: () {}\n", "Lib/tests/compile_fail/a.jai"))
        self.assertFalse(self.fixture("main :: () {}\n", "Lib/tests/a.jai"))


if __name__ == "__main__":
    unittest.main()
