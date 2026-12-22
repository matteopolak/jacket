

import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from bench.sandbox import Sandbox
from corpus import upstream_sandbox as us
from toolkit import llvm


class PolicyTests(unittest.TestCase):
    def test_a_sandbox_is_used_when_the_platform_has_one(self):
        self.assertTrue(us.policy(False, {}, available=lambda: ""))

    def test_a_platform_without_one_refuses_outside_ci(self):
        with self.assertRaises(us.Unsandboxed):
            us.policy(False, {}, available=lambda: "no sandbox on win32")

    def test_ci_runners_run_unconfined(self):
        self.assertFalse(us.policy(False, {"GITHUB_ACTIONS": "true"}, available=lambda: "no sandbox"))

    def test_only_the_explicit_flag_opens_a_local_run(self):
        self.assertFalse(us.policy(True, {}, available=lambda: ""))


class WrapTests(unittest.TestCase):
    def test_confine_wraps_and_redirects_temporary_files(self):
        with tempfile.TemporaryDirectory() as scratch:
            box = us.make_sandbox([scratch], [scratch])
            command, env = us.confine(box, Path(scratch), ["jaic", "x.jai"], {"A": "1"})
            self.assertEqual(command[-2:], ["jaic", "x.jai"])
            self.assertNotEqual(command, ["jaic", "x.jai"])
            self.assertTrue(env["TMPDIR"].startswith(str(Path(scratch))))
            self.assertEqual(env["A"], "1")

    def test_a_confined_command_does_not_see_the_callers_tokens(self):
        with tempfile.TemporaryDirectory() as scratch:
            box = us.make_sandbox([scratch], [scratch])
            _, env = us.confine(box, Path(scratch), ["x"], {"GITHUB_TOKEN": "t", "ACTIONS_RUNTIME_TOKEN": "t", "A": "1"})
            self.assertNotIn("GITHUB_TOKEN", env)
            self.assertNotIn("ACTIONS_RUNTIME_TOKEN", env)
            self.assertEqual(env["A"], "1")

    def test_a_smoke_check_keeps_one_sandbox_for_each_loopback_setting(self):
        with tempfile.TemporaryDirectory() as work:
            from corpus import upstream_smoke as smoke

            ctx = {"work": Path(work), "boxes": {False: us.make_sandbox([work], [work])}}
            for loopback in (True, True, False):
                smoke.confined(ctx, ["./prog"], {}, loopback)
            self.assertEqual(sorted(ctx["boxes"]), [False, True])
            self.assertTrue(ctx["boxes"][True].loopback)

    def test_confine_keeps_a_step_environment_override(self):
        with tempfile.TemporaryDirectory() as scratch:
            box = us.make_sandbox([scratch], [scratch])
            _, env = us.confine(box, Path(scratch), ["x"], {"HOME": "/work/home"})
            self.assertEqual(env["HOME"], "/work/home")

    def test_smoke_steps_are_wrapped_only_when_the_check_has_a_box(self):
        import upstream_smoke as smoke

        with tempfile.TemporaryDirectory() as work:
            ctx = {"work": Path(work), "boxes": {False: us.make_sandbox([work], [work])}}
            argv, _ = smoke.confined(ctx, ["./prog"], {})
            self.assertEqual(argv[-1], "./prog")
            self.assertNotEqual(argv, ["./prog"])
            self.assertEqual(smoke.confined({"work": Path(work), "boxes": {}}, ["./prog"], {"A": "1"}), (["./prog"], {"A": "1"}))
            argv, _ = smoke.confined(ctx, ["./srv"], {}, loopback=True)
            self.assertNotEqual(argv, ["./srv"])

    def test_no_sandbox_leaves_the_command_alone(self):
        self.assertEqual(us.confine(None, Path("."), ["a"], {"B": "2"}), (["a"], {"B": "2"}))

    def test_reads_cover_the_jaic_build_stdlib_and_sources_only(self):
        reads = us.jaic_reads("/b/target/debug/jaic", Path("/r/stdlib"), Path("/r/corpus/upstream"), {"JAIC_NATIVE_LIBS": "/n"})
        self.assertEqual([str(p) for p in reads][1:5], [str(Path("/r/stdlib")), str(Path("/r/corpus/upstream")), str(Path("/n")), sys.base_prefix])
        self.assertEqual(reads[0].parts[-2:], ("b", "target"))

    def test_reads_include_the_llvm_install_jaic_takes_its_tools_from(self):
        with tempfile.TemporaryDirectory() as prefix, tempfile.TemporaryDirectory() as other:
            (Path(prefix) / "bin").mkdir()
            for name in (llvm.sys_prefix_var(), "LLVM_PREFIX"):
                reads = us.jaic_reads("/b/target/debug/jaic", Path("/r/stdlib"), Path("/r/up"), {name: prefix})
                self.assertIn(Path(prefix), reads, name)
            # A folder that does not exist is not bound: the sandbox could not mount it.
            reads = us.jaic_reads("/b/target/debug/jaic", Path("/r/stdlib"), Path("/r/up"), {"LLVM_PREFIX": other + "/missing"})
            self.assertNotIn(Path(other + "/missing"), reads)


@unittest.skipUnless(sys.platform == "darwin" and not Sandbox.available(), "needs sandbox-exec")
class ConfinementTests(unittest.TestCase):
    def test_a_confined_program_cannot_write_outside_its_scratch_directory(self):
        with tempfile.TemporaryDirectory() as scratch, tempfile.TemporaryDirectory() as outside:
            box = us.make_sandbox([], [scratch])
            command, env = us.confine(box, Path(scratch), ["/usr/bin/touch", str(Path(outside) / "x")])
            self.assertNotEqual(subprocess.run(command, env=env, capture_output=True).returncode, 0)
            command, env = us.confine(box, Path(scratch), ["/usr/bin/touch", str(Path(scratch) / "x")])
            self.assertEqual(subprocess.run(command, env=env, capture_output=True).returncode, 0)


if __name__ == "__main__":
    unittest.main()
