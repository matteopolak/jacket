import json
import io
import contextlib
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from bench.sandbox import Sandbox
from corpus import setup_edits
from differential import jaic_sweep


class ExampleCaseTests(unittest.TestCase):
    def test_every_example_case_reads_and_only_run_cases_expect_output(self):
        found = list(jaic_sweep.cases("examples"))
        self.assertTrue(found)
        for cid, _path, mode, expect, _args in found:
            self.assertEqual(expect is not None, mode == "run", cid)
            if mode == "run":
                self.assertIn("contains", expect, cid)


@unittest.skipUnless(os.name == "posix", "the stand-in jaic is a shell script")
class MissingModuleTests(unittest.TestCase):
    def test_a_missing_module_stops_the_sweep_and_is_named(self):
        with tempfile.TemporaryDirectory() as tmp:
            jaic = Path(tmp) / "jaic"
            jaic.write_text(
                "#!/bin/sh\necho 'a.jai:1:1: error[module-not]: module `Extensions/Bindings/Gone` not found' >&2\nexit 1\n",
                encoding="utf-8",
            )
            jaic.chmod(0o755)
            done = subprocess.run(
                [sys.executable, jaic_sweep.__file__, "--jaic", str(jaic), "--allow-stale", "--jobs", "1",
                 "--stop-on-missing-module", "examples"],
                capture_output=True, text=True, encoding="utf-8", timeout=120,
            )
        self.assertEqual(done.returncode, 1)
        self.assertIn("module `Extensions/Bindings/Gone` not found", done.stderr)
        self.assertNotIn("passed,", done.stdout)


class StrideTests(unittest.TestCase):
    def test_every_folder_keeps_its_every_nth_case_in_id_order(self):
        found = [(cid,) for cid in ["b/3", "a/2", "a/1", "solo", "b/1", "a/3", "b/2", "a/4", "c/1"]]
        kept = [c[0] for c in jaic_sweep.every_nth(found, 3)]
        self.assertEqual(sorted(kept), ["a/1", "a/4", "b/1", "c/1", "solo"])

    def test_a_stride_of_one_keeps_every_case_as_listed(self):
        found = [("b",), ("a",)]
        self.assertEqual(jaic_sweep.every_nth(found, 1), found)


class CodegenBackendTests(unittest.TestCase):
    def test_the_codegen_row_names_the_backend_without_the_threads(self):
        stderr = (
            "> h  x86_64-unknown-linux-gnu . jaic 0.46.1\n"
            "  front end             29 ms   44%\n"
            "  codegen              9.2 ms   14%  direct . 4 threads\n"
            "  link                  22 ms   33%  /usr/bin/cc 13.3.0\n"
        )
        self.assertEqual(jaic_sweep.codegen_backend(stderr), "direct")
        self.assertEqual(
            jaic_sweep.codegen_backend("  codegen   24 ms   33%  cranelift 0.134.4 \u00b7 4 threads\n"),
            "cranelift 0.134.4",
        )

    def test_a_build_without_a_named_backend_has_none(self):
        self.assertIsNone(jaic_sweep.codegen_backend("> h\n+ checked\n"))
        self.assertIsNone(jaic_sweep.codegen_backend("  codegen   24 ms   33%  4 threads\n"))

    def test_the_tally_counts_the_builds_the_asked_backend_wrote(self):
        with mock.patch.dict(jaic_sweep.BACKENDS, {"a": "direct", "b": "llvm 23, since direct refuses"}, clear=True):
            with mock.patch("builtins.print") as printed:
                jaic_sweep.print_backends("direct")
        self.assertIn("1 of 2 builds written by direct", printed.call_args_list[0].args[0])


class DefaultTimeoutTests(unittest.TestCase):
    def test_upstream_projects_get_the_nightly_limit_and_other_sets_a_minute(self):
        self.assertEqual(jaic_sweep.default_timeout(["upstream"]), 600)
        self.assertEqual(jaic_sweep.default_timeout(["corpus", "upstream"]), 600)
        self.assertEqual(jaic_sweep.default_timeout(["corpus", "negative"]), 60)


class WorkspaceFlagsTests(unittest.TestCase):
    def test_an_interpreted_run_writes_no_workspace_output_unless_the_case_tests_the_write_phases(self):
        quiet = ["-no_workspace_output"]

        self.assertEqual(jaic_sweep.workspace_flags("run", False, {}), quiet)
        self.assertEqual(jaic_sweep.workspace_flags("run", False, {"interpreter_only": True}), quiet)
        self.assertEqual(jaic_sweep.workspace_flags("run", False, {"workspace_output": True}), [])
        self.assertEqual(jaic_sweep.workspace_flags("run", True, {}), [])
        self.assertEqual(jaic_sweep.workspace_flags("check", False, {}), [])


class CaseFilesTests(unittest.TestCase):
    def test_a_finished_case_gives_back_its_scratch_copy_and_sandbox_folder(self):
        with tempfile.TemporaryDirectory() as tmp:
            copy = Path(tmp) / "copy"
            scratch = Path(tmp) / "scratch"
            kept = Path(tmp) / "kept"
            for folder in (copy, scratch, kept):
                (folder / "inner").mkdir(parents=True)

            with mock.patch.dict(jaic_sweep.WORKDIRS, {"a": copy, "b": kept}):
                jaic_sweep.release_case("a", (Sandbox(), scratch))

                self.assertFalse(copy.exists())
                self.assertFalse(scratch.exists())
                self.assertTrue(kept.exists())
                self.assertNotIn("a", jaic_sweep.WORKDIRS)

    def test_a_case_runs_the_entry_point_in_its_scratch_copy(self):
        case = ("a", Path("/corpus/o--r/a.jai"), "check", None, [])
        c = {"id": "a", "path": "o--r/a.jai"}

        self.assertEqual(jaic_sweep.in_scratch_copy(case, c), case)

        with mock.patch.dict(jaic_sweep.WORKDIRS, {"a": Path("/scratch/a")}):
            self.assertEqual(jaic_sweep.in_scratch_copy(case, c)[1], Path("/scratch/a/o--r/a.jai"))
            self.assertEqual(jaic_sweep.in_scratch_copy(case, c)[2:], case[2:])

    def test_a_case_without_setup_gets_its_copy_when_it_starts(self):
        plain = {"id": "plain", "path": "o--r/a.jai", "mode": "run"}
        with_setup = {"id": "setup", "path": "o--r/a.jai", "mode": "run", "setup": [["true"]]}

        self.assertFalse(jaic_sweep.copy_before_setup(plain))
        self.assertTrue(jaic_sweep.copy_before_setup(with_setup))


class CaseSandboxTests(unittest.TestCase):
    def test_a_case_reads_its_own_temporary_folders_and_no_other(self):
        with tempfile.TemporaryDirectory() as other, tempfile.TemporaryDirectory() as copy:
            (Path(other) / "file").write_text("other", encoding="utf-8")
            (Path(copy) / "file").write_text("own", encoding="utf-8")
            sandbox = {"reads": jaic_sweep.sandbox_reads("/b/target/debug/jaic", Path("/r/stdlib"), Path("/r/up"))}
            with mock.patch.object(jaic_sweep, "SANDBOX", sandbox), mock.patch.object(jaic_sweep, "UPSTREAM_IDS", {"a"}), \
                    mock.patch.dict(jaic_sweep.WORKDIRS, {"a": Path(copy)}), mock.patch.object(jaic_sweep, "CASE_SCRATCH", []):
                box, scratch = jaic_sweep.case_box("a")
                try:
                    allowed = [Path(p).resolve() for p in box.reads]
                    self.assertFalse([p for p in allowed if Path(other).resolve().is_relative_to(p)])
                    if not Sandbox.available():
                        box.reads = [p for p in box.reads if Path(p).exists()]

                        def read(folder):
                            show = ["cmd.exe", "/d", "/c", "type"] if sys.platform == "win32" else ["/bin/cat"]
                            command, env = jaic_sweep.usb.confine(box, scratch, [*show, str(Path(folder) / "file")], None)
                            return subprocess.run(command, env=env, capture_output=True, text=True, encoding="utf-8")

                        self.assertEqual(read(copy).stdout, "own")
                        self.assertNotEqual(read(other).returncode, 0)
                finally:
                    box.close()
                    scratch.rmdir() if not any(scratch.iterdir()) else jaic_sweep.shutil.rmtree(scratch)


class StaleBuildTests(unittest.TestCase):
    def test_only_the_sources_cargo_compiled_into_the_binary_make_it_stale(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "a folder"
            source = root / "crates/jaic/src"
            source.mkdir(parents=True)
            binary = root / "jaic"
            compiled, gated = source / "lib.rs", source / "other_system.rs"

            for path, mtime in ((compiled, 100), (binary, 200), (gated, 300)):
                path.touch()
                os.utime(path, (mtime, mtime))

            escaped = [str(p).replace(" ", "\\ ") for p in (binary, compiled)]
            binary.with_suffix(".d").write_text(f"{escaped[0]}: {escaped[1]}\n", encoding="utf-8")

            with mock.patch.object(jaic_sweep, "ROOT", root):
                self.assertIsNone(jaic_sweep.stale_sources(binary))
                os.utime(compiled, (300, 300))
                self.assertEqual(jaic_sweep.stale_sources(binary), Path("crates/jaic/src/lib.rs"))
                # A binary with no record of its sources (copied out of the target folder).
                binary.with_suffix(".d").unlink()
                os.utime(compiled, (100, 100))
                self.assertEqual(jaic_sweep.stale_sources(binary), Path("crates/jaic/src/other_system.rs"))


class SetNameTests(unittest.TestCase):
    def test_an_unknown_set_name_lists_the_sets(self):
        with self.assertRaisesRegex(SystemExit, "unknown set `modules`.*corpus.*upstream"):
            list(jaic_sweep.cases("modules"))


class NativeLibsTests(unittest.TestCase):
    def test_a_windows_host_builds_and_uses_the_native_libraries(self):
        # mbedTLS (Http) and the other linked libraries are built on Windows too, or native
        # builds of the examples cannot link.
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            helper = root / "stdlib/Debug/debug-native/developer_tools_debug.dll"
            helper.parent.mkdir(parents=True)
            helper.touch()
            check = root / "stdlib/Check/check-native/developer_tools_check.dll"
            check.parent.mkdir(parents=True)
            check.touch()
            built = []

            def build(plat):
                built.append(plat)
                os.environ["JAIC_NATIVE_LIBS"] = f"libs-{plat}"

            with (
                mock.patch.dict(os.environ, {}, clear=False),
                mock.patch.object(jaic_sweep.sys, "platform", "win32"),
                mock.patch.object(jaic_sweep, "ROOT", root),
                mock.patch("repo_output.host_platform", return_value="windows-x64"),
                mock.patch("repo_output.shared_output_dir", return_value=root / "none"),
                mock.patch("stdlib.stdlib_runtime.use_native_libs", side_effect=build),
            ):
                os.environ.pop("JAIC_NATIVE_LIBS", None)
                jaic_sweep.use_native_libs()
                self.assertEqual(built, ["windows-x64"])
                self.assertEqual(os.environ["JAIC_NATIVE_LIBS"], "libs-windows-x64")


class CheckerHelperTests(unittest.TestCase):
    def test_the_helpers_of_debug_and_check_are_built_when_missing(self):
        # A case whose build program imports the Check plugin calls its library at compile time.
        with tempfile.TemporaryDirectory() as tmp:
            ran = []
            with (
                mock.patch.dict(os.environ, {}, clear=False),
                mock.patch.object(jaic_sweep.sys, "platform", "linux"),
                mock.patch.object(jaic_sweep, "ROOT", Path(tmp)),
                mock.patch("repo_output.shared_output_dir", return_value=Path(tmp) / "none"),
                mock.patch("stdlib.stdlib_runtime.use_native_libs",
                           side_effect=lambda plat: os.environ.update(JAIC_NATIVE_LIBS="libs")),
                mock.patch.object(jaic_sweep.subprocess, "run", side_effect=lambda command, **_: ran.append(Path(command[1]).name)),
            ):
                os.environ.pop("JAIC_NATIVE_LIBS", None)
                jaic_sweep.use_native_libs()

            self.assertEqual(ran, ["build_developer_debug.py", "build_developer_check.py"])


class SetupCommandTests(unittest.TestCase):
    def test_jacket_in_a_setup_command_is_the_binary_next_to_jaic_and_ignores_the_users_git_config(self):
        with tempfile.TemporaryDirectory() as tmp:
            jaic = Path(tmp) / "jaic"
            jacket = Path(tmp) / "jacket"
            jaic.write_text("", encoding="utf-8")
            jacket.write_text("", encoding="utf-8")
            command, env = jaic_sweep.setup_command(["{jacket}", "migrate", "--apply", "."], str(jaic), {"A": "1"})
            self.assertEqual(command, [str(jacket), "migrate", "--apply", "."])
            self.assertEqual(env["A"], "1")
            self.assertEqual(env["GIT_CONFIG_GLOBAL"], os.devnull)
            self.assertEqual(env["GIT_CONFIG_SYSTEM"], os.devnull)
            # Any other command is left as written.
            self.assertEqual(jaic_sweep.setup_command(["make"], str(jaic), {"A": "1"}), (["make"], {"A": "1"}))
            jacket.unlink()
            with self.assertRaisesRegex(SystemExit, "build jacket"):
                jaic_sweep.setup_command(["{jacket}"], str(jaic), {})


    def test_jaic_in_a_setup_command_is_the_compiler_under_test(self):
        command, env = jaic_sweep.setup_command(["{jaic}", "build.jai", "-interp"], "/opt/jaic", {"A": "1"})
        self.assertEqual(command, ["/opt/jaic", "build.jai", "-interp"])
        self.assertEqual(env, {"A": "1"})


class MissingEntryPointTests(unittest.TestCase):
    def test_a_run_whose_directory_is_gone_is_a_failed_run_not_a_crash(self):
        # A repository that moved its tests/ folder leaves an upstream case with no directory to run in.
        with tempfile.TemporaryDirectory() as tmp:
            gone = Path(tmp) / "tests"
            out, err, code = jaic_sweep.run_limited([sys.executable, "-c", "pass"], gone, 30, 1 << 30)
        self.assertEqual((out, code), ("", -1))
        self.assertIn(str(gone), err)
        self.assertIn("does not exist", err)

    def test_setup_commands_of_a_case_whose_directory_is_gone_are_skipped(self):
        case = {"id": "moved", "path": "repo/tests/main.jai", "mode": "run", "setup": ["make"]}
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            with (
                mock.patch.object(jaic_sweep, "UPSTREAM", root),
                mock.patch.object(jaic_sweep.subprocess, "run", return_value=mock.Mock(returncode=0)) as run,
            ):
                jaic_sweep.run_setup(case, "jaic")
                run.assert_not_called()
                (root / "repo/tests").mkdir(parents=True)
                jaic_sweep.run_setup(case, "jaic")
                self.assertEqual(run.call_args.kwargs["cwd"], root / "repo/tests")


class UnfetchedRepositoryTests(unittest.TestCase):
    """A repository that could not be fetched fails its own cases by name; the other cases still run."""

    def test_its_cases_fail_and_the_others_run(self):
        cases = [
            {"id": "gone-case", "path": "o--gone/main.jai", "mode": "check", "setup": ["make"], "copy": ["o--gone"]},
            {"id": "here-case", "path": "o--here/main.jai", "mode": "check"},
        ]
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            (root / "o--here").mkdir()
            (root / "o--here/main.jai").write_text("", encoding="utf-8")
            results = root / "results.json"
            ran = []
            argv = ["jaic_sweep.py", "--jaic", "jaic", "--allow-stale", "--no-sandbox", "--results", str(results), "upstream"]
            with (
                mock.patch.object(jaic_sweep, "UPSTREAM", root),
                mock.patch.object(jaic_sweep.upstream_manifest, "cases", lambda *_: cases),
                mock.patch.object(jaic_sweep, "use_native_libs"),
                mock.patch.object(jaic_sweep, "run_limited", lambda command, *_, **__: ran.append(command) or ("", "", 0)),
                mock.patch.object(jaic_sweep.sys, "argv", argv),
                contextlib.redirect_stdout(io.StringIO()),
                contextlib.redirect_stderr(io.StringIO()),
                self.assertRaises(SystemExit) as stopped,
            ):
                jaic_sweep.main()
            rows = {row["id"]: row for row in json.loads(results.read_text(encoding="utf-8"))}
        self.assertEqual(stopped.exception.code, 1)
        self.assertEqual(rows["gone-case"]["outcome"], "fail")
        self.assertIn("o--gone was not fetched", rows["gone-case"]["detail"])
        self.assertEqual(rows["here-case"]["outcome"], "pass")
        self.assertEqual(len(ran), 1)


class InterpreterOnlyTests(unittest.TestCase):
    def test_an_upstream_case_can_say_its_output_comes_from_the_compiler(self):
        self.addCleanup(jaic_sweep.UPSTREAM_INTERPRETER_ONLY.clear)
        with tempfile.TemporaryDirectory() as tmp:
            manifest = Path(tmp) / "cases.json"
            manifest.write_text(
                '[{"id": "x-ct", "path": "o--r/x.jai", "mode": "run", "interpreter_only": "prints at compile time"},'
                ' {"id": "x-rt", "path": "o--r/y.jai", "mode": "run"}]', encoding="utf-8"
            )
            with mock.patch.object(jaic_sweep, "UPSTREAM_CASES", manifest):
                list(jaic_sweep.cases("upstream"))
        self.assertEqual(jaic_sweep.UPSTREAM_INTERPRETER_ONLY.get("x-ct"), "prints at compile time")
        self.assertNotIn("x-rt", jaic_sweep.UPSTREAM_INTERPRETER_ONLY)


class FailureCauseTests(unittest.TestCase):
    def test_a_warning_that_quotes_source_with_the_word_error_is_not_the_cause(self):
        err = (
            "module.jai:84:10: warning[deprecated-backtick]: `` `cursor `` is deprecated\n"
            "        if (!`cursor) parse_error(`p, .out_of_memory);\n"
            "module.jai:1:1: error[module-parameters]: #module_parameters can only be used at the top level\n"
        )
        self.assertTrue(jaic_sweep.failure_cause(err).startswith("module.jai:1:1: error[module-parameters]"))

    def test_a_run_with_no_diagnostic_names_its_first_line_or_its_exit(self):
        self.assertEqual(jaic_sweep.failure_cause("boom\nmore\n"), "boom")
        self.assertIn("exit 3", jaic_sweep.failure_cause("", 3, "out"))


class ScratchCopyTests(unittest.TestCase):
    def test_a_native_build_of_a_run_case_works_in_a_scratch_copy_of_its_project(self):
        # A build program writes `.build/` and objects beside its source; the pinned corpus is read-only.
        run = {"id": "r", "path": "repo/main.jai", "mode": "run"}
        self.assertFalse(jaic_sweep.needs_workdir(run, native=False))
        self.assertTrue(jaic_sweep.needs_workdir(run, native=True))

    def test_a_check_case_never_needs_a_scratch_copy_to_build_natively(self):
        check = {"id": "c", "path": "repo/main.jai", "mode": "check"}
        self.assertFalse(jaic_sweep.needs_workdir(check, native=True))

    def test_cases_that_build_or_set_up_always_have_one(self):
        for extra in ({"mode": "build"}, {"mode": "check", "setup": [["true"]]}, {"mode": "check", "run_after": "x"}):
            case = {"id": "b", "path": "repo/main.jai", **extra}
            self.assertTrue(jaic_sweep.needs_workdir(case, native=False))


class CoverageIngestTests(unittest.TestCase):
    def test_a_failed_ingest_stops_the_sweep_with_its_output(self):
        with tempfile.TemporaryDirectory() as scratch:
            exe = Path(scratch) / "prog"
            (Path(scratch) / "prog.1.cov").write_text("", encoding="utf-8")
            failed = mock.Mock(returncode=3, stdout="", stderr="bad cov")
            with (
                mock.patch.object(jaic_sweep, "COVERAGE_DIR", Path(scratch)),
                mock.patch.object(jaic_sweep.subprocess, "run", return_value=failed),
            ):
                with self.assertRaisesRegex(SystemExit, "(?s)coverage ingest of .*failed \\(exit 3\\).*bad cov"):
                    jaic_sweep.ingest_coverage(exe, Path("a/b.jai"))


class SetupStepTests(unittest.TestCase):
    def sweep(self, setup, files, extra=()):
        """Runs `jaic_sweep.py upstream` over one case with `setup` in a project holding `files`; returns
        its results row, the number of jaic runs, and the pinned project's files afterwards."""
        cases = [{"id": "c", "path": "o--r/main.jai", "mode": "check", "setup": setup, "copy": ["o--r"]}]
        ran = []
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            (root / "o--r").mkdir()
            for name, data in {"main.jai": b"", **files}.items():
                (root / "o--r" / name).write_bytes(data)
            results = root / "results.json"
            argv = ["jaic_sweep.py", "--jaic", "jaic", "--allow-stale", "--no-sandbox", "--results", str(results), *extra, "upstream"]
            with (
                mock.patch.object(jaic_sweep, "UPSTREAM", root),
                mock.patch.object(jaic_sweep.upstream_manifest, "cases", lambda *_: cases),
                mock.patch.object(jaic_sweep, "use_native_libs"),
                mock.patch.object(jaic_sweep, "run_limited", lambda command, cwd, *_, **__: ran.append(command) or ("", "", 0)),
                mock.patch.object(jaic_sweep.sys, "argv", argv),
                contextlib.redirect_stdout(io.StringIO()),
                contextlib.redirect_stderr(io.StringIO()),
                self.assertRaises(SystemExit),
            ):
                jaic_sweep.main()
            row = json.loads(results.read_text(encoding="utf-8"))[0]
            after = {p.name: p.read_bytes() for p in (root / "o--r").iterdir()}
        return row, len(ran), after

    def test_a_step_that_fails_fails_the_case_and_nothing_is_compiled(self):
        script = "import sys; print('no such tool'); sys.exit(3)"
        row, compiled, _ = self.sweep([[sys.executable, "-c", script]], {})
        self.assertEqual((row["outcome"], compiled), ("fail", 0))
        self.assertIn("setup step 1 failed (exit 3)", row["detail"])
        self.assertIn("no such tool", row["detail"])

    def test_a_step_that_cannot_start_fails_the_case(self):
        row, compiled, _ = self.sweep([["jaic-sweep-no-such-program"]], {})
        self.assertEqual((row["outcome"], compiled), ("fail", 0))
        self.assertIn("setup step 1 could not start", row["detail"])

    def test_edits_and_appends_change_the_copy_and_never_the_pinned_project(self):
        steps = [
            {"edit": "a.jai", "replace": "old", "with": "new"},
            {"append": "a.jai", "text": "tail\n"},
            {"append": "made.jai", "text": "x\n"},
        ]
        seen = []
        real = jaic_sweep.release_case

        def release(cid, box):
            root = jaic_sweep.WORKDIRS[cid] / "o--r"
            seen.extend([(root / "a.jai").read_bytes(), (root / "made.jai").read_bytes()])
            real(cid, box)

        with mock.patch.object(jaic_sweep, "release_case", release):
            row, compiled, after = self.sweep(steps, {"a.jai": b"old old\r\n"})
        self.assertEqual((row["outcome"], compiled), ("pass", 1))
        self.assertEqual(seen, [b"new new\r\ntail\n", b"x\n"])
        self.assertEqual(after, {"main.jai": b"", "a.jai": b"old old\r\n"})

    def test_a_text_that_is_not_there_fails_the_case(self):
        row, compiled, _ = self.sweep([{"edit": "main.jai", "replace": "gone", "with": ""}], {})
        self.assertEqual((row["outcome"], compiled), ("fail", 0))
        self.assertIn("does not contain 'gone'", row["detail"])

    def test_a_path_outside_the_scratch_copy_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp).resolve()
            root, outside = base / "copy", base / "outside.jai"
            root.mkdir()
            outside.write_bytes(b"old")
            names = ["../outside.jai", str(outside)]
            try:
                (root / "link.jai").symlink_to(outside)
                names.append("link.jai")
            except OSError:
                pass  # Windows without the privilege to make links
            for name in names:
                for step in ({"edit": name, "replace": "old", "with": "new"}, {"append": name, "text": "new"}):
                    with self.assertRaisesRegex(setup_edits.SetupError, "outside"):
                        setup_edits.apply(step, root, root)
            self.assertEqual(outside.read_bytes(), b"old")

    def test_a_misspelled_step_is_refused(self):
        with self.assertRaisesRegex(setup_edits.SetupError, "a step is"):
            setup_edits.apply({"edit": "a.jai", "find": "x", "with": "y"}, Path("."), Path("."))


if __name__ == "__main__":
    unittest.main()
