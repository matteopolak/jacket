"""The pre-commit hook formats with this checkout's jaifmt, building it when missing, or fails."""
import contextlib
import io
import os
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import dev


class HookJaifmtTests(unittest.TestCase):
    def pick(self, stamp: str | None, installed: str = "/opt/bin/jaifmt") -> str | None:
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "jaifmt"
            out.write_text("", encoding="utf-8")
            if stamp is not None:
                dev.jaifmt_stamp(out).write_text(stamp, encoding="utf-8")
            with patch.object(dev, "jaifmt_path", return_value=out), \
                    patch.object(dev, "hook_jaic", return_value=None), \
                    patch.object(dev, "hook_warn"), \
                    patch("shutil.which", return_value=installed):
                found = dev.hook_jaifmt(dev.Hook(Path(tmp)))
                return None if found is None else ("ours" if found == str(out) else found)

    def test_uses_this_checkouts_build(self):
        self.assertEqual(self.pick(str(dev.ROOT)), "ours")

    def test_never_falls_back_to_an_installed_jaifmt(self):
        # Another checkout's build is refused (and, as `hook_jaic` is None here, cannot be rebuilt: the hook fails).
        self.assertIsNone(self.pick("/some/other/checkout"))


class MissingJaifmtTests(unittest.TestCase):
    """With no jaifmt from this checkout, the hook builds one, and fails (never skips) when it cannot."""

    def check(self, *, jaic: Path | None, rebuilds: bool) -> tuple[dev.Hook, list[str], str]:
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "jaifmt"
            hook = dev.Hook(Path(tmp))
            ran: list[str] = []

            def rebuild(_jaic, quiet=False):
                if rebuilds:
                    out.write_text("", encoding="utf-8")
                    dev.jaifmt_stamp(out).write_text(str(dev.ROOT), encoding="utf-8")
                return rebuilds

            err = io.StringIO()
            with patch.object(dev, "jaifmt_path", return_value=out), \
                    patch.object(dev, "hook_jaic", return_value=jaic), \
                    patch.object(dev, "rebuild_jaifmt", side_effect=rebuild), \
                    patch.object(dev, "hook_jailint", return_value=None), \
                    patch.object(dev, "run_captured", side_effect=lambda cmd, **_: (ran.append(cmd[0]), (0, ""))[1]), \
                    contextlib.redirect_stderr(err):
                dev.check_jai(hook, ["a.jai"])
            return hook, ["ours" if r == str(out) else r for r in ran], err.getvalue()

    def test_builds_a_missing_jaifmt_and_checks_with_it(self):
        hook, ran, _ = self.check(jaic=Path("/bin/jaic"), rebuilds=True)
        self.assertFalse(hook.failed)
        self.assertEqual(ran, ["ours"])

    def test_fails_when_it_cannot_build_one(self):
        hook, ran, err = self.check(jaic=Path("/bin/jaic"), rebuilds=False)
        self.assertTrue(hook.failed)
        self.assertEqual(ran, [])
        self.assertIn("could not rebuild", err)

    def test_fails_without_a_build_and_says_how_to_get_one(self):
        hook, ran, err = self.check(jaic=None, rebuilds=False)
        self.assertTrue(hook.failed)
        self.assertEqual(ran, [])
        self.assertIn("python3 tools/dev/dev.py ensure-jaifmt", err)

    def test_a_bad_jacket_jaifmt_fails(self):
        hook = dev.Hook(Path("/tmp"))
        with patch.dict(os.environ, {"JACKET_JAIFMT": "/no/such/jaifmt"}), contextlib.redirect_stderr(io.StringIO()):
            self.assertIsNone(dev.hook_jaifmt(hook))
        self.assertTrue(hook.failed)


class RebuildTests(unittest.TestCase):
    """The rebuild runs jaic with this checkout's stdlib and reports why it fails."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.dir = Path(self.tmp.name)
        self.out = self.dir / "jaifmt"

    def fake_jaic(self, body: str) -> Path:
        path = self.dir / "jaic"
        path.write_text("#!/bin/sh\n" + body, encoding="utf-8")
        path.chmod(0o755)
        return path

    def rebuild(self, jaic: Path, **env: str):
        err = io.StringIO()
        with patch.object(dev, "jaifmt_path", return_value=self.out), \
                patch.dict(os.environ, env), contextlib.redirect_stderr(err):
            return dev.rebuild_jaifmt(jaic, quiet=True), err.getvalue()

    def test_jaic_gets_this_checkouts_stdlib(self):
        # A jaic from a deleted worktree has that worktree's stdlib path built in.
        jaic = self.fake_jaic('[ "$JAIC_STDLIB" = "%s" ] || { echo "cannot find the standard library" >&2; exit 1; }\n'
                              'echo > "$4"\n' % (dev.ROOT / "stdlib"))
        built, _ = self.rebuild(jaic, JAIC_STDLIB="/gone/stdlib")
        self.assertTrue(built)

    def test_a_failed_rebuild_shows_the_compiler_output(self):
        jaic = self.fake_jaic('echo "cannot find the standard library" >&2; exit 1\n')
        built, err = self.rebuild(jaic)
        self.assertFalse(built)
        self.assertIn("cannot find the standard library", err)

    def test_the_hook_fails_instead_of_using_a_stale_jaifmt(self):
        self.out.write_text("", encoding="utf-8")
        dev.jaifmt_stamp(self.out).write_text(str(dev.ROOT), encoding="utf-8")
        old = self.dir / "jaic"
        old.write_text("", encoding="utf-8")
        os.utime(self.out, (1, 1))
        hook = dev.Hook(self.dir)
        err = io.StringIO()
        with patch.object(dev, "jaifmt_path", return_value=self.out), \
                patch.object(dev, "hook_jaic", return_value=old), \
                patch.object(dev, "rebuild_jaifmt", return_value=False), \
                contextlib.redirect_stderr(err):
            found = dev.hook_jaifmt(hook)
        self.assertIsNone(found)
        self.assertTrue(hook.failed)


if __name__ == "__main__":
    unittest.main()


class StdlibTests(unittest.TestCase):
    """Tools dev.py runs read this checkout's stdlib, even when built from another checkout."""

    def test_sets_this_checkouts_stdlib_when_unset(self):
        with patch.dict(os.environ, {}, clear=True):
            dev.use_this_checkouts_stdlib()
            self.assertEqual(os.environ["JAIC_STDLIB"], str(dev.ROOT / "stdlib"))

    def test_keeps_a_stdlib_the_caller_chose(self):
        with patch.dict(os.environ, {"JAIC_STDLIB": "/elsewhere/stdlib"}, clear=True):
            dev.use_this_checkouts_stdlib()
            self.assertEqual(os.environ["JAIC_STDLIB"], "/elsewhere/stdlib")
