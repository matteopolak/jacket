"""The pre-commit hook lints with this checkout's jailint or not at all."""
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import dev
import path_glob


class HookJailintTests(unittest.TestCase):
    def pick(self, *, builds: bool, fresh: bool = False, existing: bool = True) -> tuple[str | None, bool]:
        with tempfile.TemporaryDirectory() as tmp:
            binary = Path(tmp) / "jailint"
            if existing:
                binary.write_text("", encoding="utf-8")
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

    def test_builds_the_optimized_jailint(self):
        with tempfile.TemporaryDirectory() as tmp:
            hook = dev.Hook(Path(tmp))
            with patch.object(dev, "run_captured", return_value=(0, "")) as ran, \
                    patch.object(dev, "cargo_target_dir_is_own", return_value=True), \
                    patch("shutil.which", side_effect=lambda name: "/opt/bin/" + name):
                found = dev.hook_jailint(hook)
        built = [call.args[0] for call in ran.call_args_list if call.args and call.args[0][:2] == ["cargo", "build"]]
        self.assertEqual(built, [["cargo", "build", "--quiet", "--release", "-p", "jailint"]])
        self.assertEqual(found, str(dev.cargo_binary("jailint", "release")))

    def test_a_failed_build_fails_the_hook_instead_of_using_another_jailint(self):
        self.assertEqual(self.pick(builds=False, fresh=False), (None, True))

    def test_never_falls_back_to_an_installed_jailint(self):
        with patch.dict(os.environ, {"JAI_HOOK_NO_BUILD": "1"}):
            # No jailint from this checkout: the hook fails rather than lint with another or not at all.
            self.assertEqual(self.pick(builds=False, existing=False), (None, True))
            self.assertEqual(self.pick(builds=False, fresh=False), (None, True))
            self.assertEqual(self.pick(builds=False, fresh=True), ("ours", False))

    def test_a_build_that_never_finishes_fails_instead_of_hanging(self):
        status, output = dev.run_captured([sys.executable, "-c", "import time; time.sleep(30)"], timeout=0.2)
        self.assertEqual(status, 124)
        self.assertIn("still running", output)


class NegativeFixtureTests(unittest.TestCase):
    def fixture(self, text: str, name: str = "a.jai") -> bool:
        with tempfile.TemporaryDirectory() as tmp:
            (Path(tmp) / name).parent.mkdir(parents=True, exist_ok=True)
            (Path(tmp) / name).write_text(text, encoding="utf-8")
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


class GlobTests(unittest.TestCase):
    def test_the_patterns_of_the_shared_cases_match_as_jailint_does(self):
        cases = dev.ROOT / "tests" / "glob" / "cases.txt"
        ran = 0
        for line in cases.read_text(encoding="utf-8").splitlines():
            if not line or line.startswith("#"):
                continue
            pattern, path, want = line.split("\t")
            self.assertEqual(path_glob.matches(pattern, path), want == "match", line)
            ran += 1
        self.assertGreater(ran, 20)


class LintExcludeTests(unittest.TestCase):
    def excluded(self, path: str, exclude: str = '["tests/lint/**", "fuzz/**"]') -> bool:
        with tempfile.TemporaryDirectory() as tmp:
            config = Path(tmp) / "jacket.toml"
            config.write_text(f"[lint]\nexclude = {exclude}\n", encoding="utf-8")
            return dev.lint_excluded(config, path)

    def test_the_files_a_folder_scan_skips_are_left_out(self):
        self.assertTrue(self.excluded("tests/lint/double_free/bad.jai"))
        self.assertTrue(self.excluded("fuzz/seed.jai"))

    def test_other_files_are_linted(self):
        self.assertFalse(self.excluded("tests/corpus/a.jai"))
        self.assertFalse(self.excluded("stdlib/Basic/module.jai"))

    def test_no_config_or_no_setting_excludes_nothing(self):
        with tempfile.TemporaryDirectory() as tmp:
            self.assertFalse(dev.lint_excluded(Path(tmp) / "jacket.toml", "tests/lint/a.jai"))
        self.assertFalse(self.excluded("tests/lint/a.jai", "[]"))

    def test_this_repository_leaves_out_the_lint_rule_cases(self):
        self.assertTrue(dev.lint_excluded(dev.ROOT / "jacket.toml", "tests/lint/unconditional_recursion/bad.jai"))

    def test_the_hook_lints_only_files_the_setting_keeps(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            (tmp / "jacket.toml").write_text('[lint]\nexclude = ["tests/lint/**"]\n', encoding="utf-8")
            for name in ("tests/lint/x/bad.jai", "src/main.jai"):
                (ROOT_FILE := tmp / name).parent.mkdir(parents=True, exist_ok=True)
                ROOT_FILE.write_text("main :: () {}\n", encoding="utf-8")
            hook = dev.Hook(tmp)
            seen: list[list[str]] = []

            def capture(cmd, **_):
                seen.append(cmd)
                return 0, ""

            with patch.object(dev, "ROOT", tmp), \
                    patch.object(dev, "hook_jailint", return_value="jailint"), \
                    patch.object(dev, "run_captured", side_effect=capture), \
                    patch.object(dev, "hook_warn"):
                hook.skip = {"jaifmt"}
                dev.check_jai(hook, ["tests/lint/x/bad.jai", "src/main.jai"])
            linted = [c for c in seen if c and c[0] == "jailint"]
            self.assertEqual(len(linted), 1)
            self.assertEqual(linted[0][-1:], ["src/main.jai"])


if __name__ == "__main__":
    unittest.main()
