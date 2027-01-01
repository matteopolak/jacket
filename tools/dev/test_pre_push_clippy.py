"""Tests for the pre-push clippy hook's package selection."""

import io
import json
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import pre_push_clippy


class PackagesTests(unittest.TestCase):
    def test_non_rust_changes_need_no_cargo(self):
        with mock.patch("shutil.which", return_value=None):
            self.assertEqual(pre_push_clippy.packages({"docs/a.md"}), [])

    def test_missing_cargo_fails_with_an_install_hint(self):
        with mock.patch("shutil.which", return_value=None):
            with self.assertRaisesRegex(SystemExit, "cargo not found: install Rust"):
                pre_push_clippy.packages({"crates/jaic/src/main.rs"})

    def test_failed_metadata_fails(self):
        failed = subprocess.CompletedProcess([], 101, "", "no lockfile")
        with mock.patch("shutil.which", return_value="/bin/cargo"), mock.patch("subprocess.run", return_value=failed):
            with self.assertRaisesRegex(SystemExit, "(?s)cargo metadata failed.*no lockfile"):
                pre_push_clippy.packages({"Cargo.toml"})

    def test_jaic_is_linted_for_the_systems_the_host_is_not(self):
        calls = []

        def run(command, **_):
            calls.append(command)
            listed = "x86_64-pc-windows-msvc\naarch64-apple-darwin\n" if command[0] == "rustup" else ""
            return subprocess.CompletedProcess(command, 0, listed, "")

        for system, linted in (("Linux", ["x86_64-pc-windows-msvc", "aarch64-apple-darwin"]),
                               ("Darwin", ["x86_64-pc-windows-msvc"]), ("Windows", ["aarch64-apple-darwin"])):
            calls.clear()
            with mock.patch("platform.system", return_value=system), mock.patch("subprocess.run", side_effect=run):
                self.assertEqual(pre_push_clippy.lint_other_systems(["jaic"]), 0)
            targets = [after for flag, after in zip(calls[-1], calls[-1][1:], strict=False) if flag == "--target"]
            self.assertEqual(targets, linted, system)

    def test_a_missing_rust_target_fails_with_the_command_that_adds_it(self):
        none = subprocess.CompletedProcess([], 0, "x86_64-unknown-linux-gnu\n", "")
        with (mock.patch("platform.system", return_value="Darwin"), mock.patch("subprocess.run", return_value=none),
              mock.patch("sys.stderr", new_callable=io.StringIO) as err):
            self.assertEqual(pre_push_clippy.lint_other_systems(["jaic"]), 1)
        self.assertIn("rustup target add x86_64-pc-windows-msvc", err.getvalue())

    def test_a_change_outside_jaic_needs_no_other_target(self):
        with mock.patch("subprocess.run", side_effect=AssertionError("nothing to run")):
            self.assertEqual(pre_push_clippy.lint_other_systems(["jacket"]), 0)

    def test_workspace_wide_files_select_every_package(self):
        metadata = subprocess.CompletedProcess([], 0, json.dumps({"packages": [
            {"name": "jaic", "manifest_path": str(pre_push_clippy.ROOT / "crates/jaic/Cargo.toml")},
            {"name": "jacket", "manifest_path": str(pre_push_clippy.ROOT / "crates/jacket/Cargo.toml")},
        ]}), "")
        for file in ("rust-toolchain.toml", "Cargo.toml", "Cargo.lock", ".cargo/config.toml", "clippy.toml"):
            with mock.patch("shutil.which", return_value="/bin/cargo"), mock.patch("subprocess.run", return_value=metadata):
                self.assertEqual(pre_push_clippy.packages({file}), ["jacket", "jaic"], file)


class FuzzTests(unittest.TestCase):
    def test_a_crate_the_fuzz_workspace_builds_needs_it_checked(self):
        self.assertIn("jaic", pre_push_clippy.fuzz_crates())
        self.assertTrue(pre_push_clippy.needs_fuzz_check({"crates/jaic/src/lib.rs"}, ["jaic"]))

    def test_a_change_to_the_fuzz_workspace_itself_needs_it_checked(self):
        for file in ("fuzz/harness/src/lib.rs", "fuzz/harness/Cargo.toml", "fuzz/Cargo.lock"):
            self.assertTrue(pre_push_clippy.needs_fuzz_check({file}, []), file)

    def test_other_changes_leave_it_alone(self):
        self.assertFalse(pre_push_clippy.needs_fuzz_check({"fuzz/targets.json", "docs/a.md"}, []))
        self.assertFalse(pre_push_clippy.needs_fuzz_check({"crates/rust-spacing/src/main.rs"}, ["rust-spacing"]))

    def test_a_push_needs_a_stamp_with_the_fuzz_check(self):
        with mock.patch.object(pre_push_clippy, "packages", return_value=["jaic"]):
            self.assertEqual(pre_push_clippy.required({"crates/jaic/src/lib.rs"}),
                             ["jaic", pre_push_clippy.FUZZ_CHECK])


class ChangedFilesTests(unittest.TestCase):
    def test_a_rebased_branch_is_compared_with_the_default_branch(self):
        # After a rebase the remote tip is an old base; what `check` linted is the change against main.
        calls = []

        def git(*args):
            calls.append(args)
            if "diff" in args:
                return "crates/a/src/lib.rs\n"
            return {"merge-base": "base\n"}.get(args[0], "commit\n")

        with mock.patch.object(pre_push_clippy, "git", side_effect=git):
            files = pre_push_clippy.changed_files(["refs/heads/x new refs/heads/x old"])
        self.assertEqual(files, {"crates/a/src/lib.rs"})
        self.assertIn(("merge-base", "new", "origin/main"), calls)
        self.assertIn(("-c", "core.quotepath=off", "diff", "--name-only", "--no-renames", "base...new"), calls)


    def test_renamed_non_ascii_and_untracked_files_are_seen(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)

            def run(*args):
                subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@example.com", "-c",
                                "commit.gpgsign=false", *args], cwd=root, check=True, capture_output=True)

            run("init", "-q")
            (root / "old name.rs").write_text("fn a() {}\n", encoding="utf-8")
            run("add", "-A")
            run("commit", "-qm", "a")
            run("update-ref", "refs/remotes/origin/main", "HEAD")
            run("mv", "old name.rs", "n\u00e9w.rs")
            run("commit", "-qm", "b")

            with mock.patch.object(pre_push_clippy, "ROOT", root):
                files = pre_push_clippy.changed_files(["HEAD HEAD HEAD x"])
                self.assertEqual(files, {"old name.rs", "n\u00e9w.rs"})
                self.assertFalse(pre_push_clippy.dirty_rust())
                (root / "folder").mkdir()
                (root / "folder" / "lib.rs").write_text("", encoding="utf-8")
                self.assertTrue(pre_push_clippy.dirty_rust())


class StdlibTests(unittest.TestCase):
    def test_stdlib_sources_need_their_tests(self):
        files = {"stdlib/Basic/module.jai", "stdlib/Csv/tests/a.jai", "stdlib/Csv/data.bin", "docs/a.md"}
        with mock.patch("shutil.which", return_value=None):
            self.assertEqual(pre_push_clippy.required(files), [pre_push_clippy.STDLIB_TESTS])
        self.assertEqual(pre_push_clippy.stdlib_files(files), ["stdlib/Basic/module.jai", "stdlib/Csv/tests/a.jai"])

    def test_a_change_runs_the_tests_of_its_module(self):
        files = ["stdlib/Print_Vars/tests/log-vars.jai", "stdlib/Windows_Utf8/tests/basics/main.jai",
                 "stdlib/Extensions/Json/module.jai", "stdlib/Extensions/Json/tests/basics.jai"]
        self.assertEqual(pre_push_clippy.stdlib_roots(files),
                         ["stdlib/Extensions/Json", "stdlib/Print_Vars", "stdlib/Windows_Utf8"])

    def test_a_stdlib_push_needs_a_stamp_with_its_tests(self):
        line = "refs/heads/x abc refs/heads/x " + "0" * 40
        tests = pre_push_clippy.STDLIB_TESTS
        with (
            mock.patch.object(pre_push_clippy, "changed_files", return_value={"stdlib/Basic/module.jai"}),
            mock.patch.object(pre_push_clippy, "tree_of", return_value="T"),
        ):
            self.assertEqual(pre_push_clippy.unlinted([line], {"T": set()}), [("abc", [tests])])
            self.assertEqual(pre_push_clippy.unlinted([line], {"T": {tests}}), [])


class NoCargoTests(unittest.TestCase):
    def test_opt_in_skips_clippy_without_reading_refs(self):
        with mock.patch.dict("os.environ", {"JACKET_HOOKS_NO_CARGO": "1"}), mock.patch("sys.stdin") as stdin:
            self.assertEqual(pre_push_clippy.main(), 0)
        stdin.read.assert_not_called()


class ChangedFilesInARepositoryTests(unittest.TestCase):
    def test_a_rebased_push_counts_only_the_branch_changes(self):
        with tempfile.TemporaryDirectory() as dir:
            def run(*args):
                return subprocess.run(["git", *args], cwd=dir, check=True, capture_output=True, text=True, encoding="utf-8").stdout.strip()

            def commit(name):
                Path(dir, name).write_text(name, encoding="utf-8")
                run("add", name)
                run("commit", "-q", "-m", name)
                return run("rev-parse", "HEAD")

            run("init", "-q", "-b", "main")
            run("config", "user.email", "t@t")
            run("config", "user.name", "t")
            run("config", "commit.gpgsign", "false")
            commit("base.rs")
            run("checkout", "-q", "-b", "x")
            pushed = commit("branch.rs")
            run("checkout", "-q", "main")
            commit("main.rs")
            run("update-ref", "refs/remotes/origin/main", "main")
            run("checkout", "-q", "-b", "rebased")
            rebased = commit("branch.rs")
            with mock.patch.object(pre_push_clippy, "ROOT", Path(dir)):
                files = pre_push_clippy.changed_files([f"refs/heads/x {rebased} refs/heads/x {pushed}"])
                self.assertEqual(files, {"branch.rs"})
                plain = pre_push_clippy.changed_files([f"refs/heads/x {pushed} refs/heads/x {run('rev-parse', 'main~1')}"])
                self.assertEqual(plain, {"branch.rs"})


class MissingDefaultBranchTests(unittest.TestCase):
    def test_a_clone_without_the_default_branch_fails_with_the_command_that_fetches_it(self):
        with tempfile.TemporaryDirectory() as dir:
            def run(*args):
                return subprocess.run(["git", *args], cwd=dir, check=True, capture_output=True, text=True, encoding="utf-8").stdout.strip()

            run("init", "-q", "-b", "x")
            run("-c", "user.email=t@t", "-c", "user.name=t", "-c", "commit.gpgsign=false", "commit", "-q", "--allow-empty", "-m", "x")
            line = f"refs/heads/x {run('rev-parse', 'HEAD')} refs/heads/x {pre_push_clippy.ZERO}"
            with mock.patch.object(pre_push_clippy, "ROOT", Path(dir)):
                for ask in (pre_push_clippy.changed_files, pre_push_clippy.pushed_diffs):
                    with self.assertRaises(SystemExit) as failed:
                        ask([line])
                    self.assertIn("git fetch origin main:refs/remotes/origin/main", str(failed.exception))


class StampTests(unittest.TestCase):
    def test_stamps_round_trip_and_keep_the_latest(self):
        with tempfile.TemporaryDirectory() as dir:
            path = Path(dir) / "ok"
            self.assertEqual(pre_push_clippy.read_stamps(path), {})
            for n in range(pre_push_clippy.KEPT_STAMPS + 3):
                pre_push_clippy.write_stamp(path, f"t{n}", ["b", "a"])
            stamps = pre_push_clippy.read_stamps(path)
            self.assertEqual(len(stamps), pre_push_clippy.KEPT_STAMPS)
            self.assertNotIn("t0", stamps)
            self.assertEqual(stamps["t22"], {"a", "b"})

    def test_a_push_needs_a_stamp_covering_its_packages(self):
        line = "refs/heads/x abc refs/heads/x " + "0" * 40
        with (
            mock.patch.object(pre_push_clippy, "changed_files", return_value={"f"}),
            mock.patch.object(pre_push_clippy, "packages", return_value=["jaic", "jacket"]),
            mock.patch.object(pre_push_clippy, "needs_fuzz_check", return_value=False),
            mock.patch.object(pre_push_clippy, "tree_of", return_value="T"),
        ):
            self.assertEqual(pre_push_clippy.unlinted([line], {}), [("abc", ["jaic", "jacket"])])
            self.assertEqual(pre_push_clippy.unlinted([line], {"T": {"jaic"}}), [("abc", ["jaic", "jacket"])])
            self.assertEqual(pre_push_clippy.unlinted([line], {"T": {"jaic", "jacket", "x"}}), [])
            self.assertEqual(pre_push_clippy.unlinted([line], {"other": {"jaic", "jacket"}}), [("abc", ["jaic", "jacket"])])

    def test_the_hook_never_runs_cargo(self):
        line = "refs/heads/x abc refs/heads/x " + "0" * 40
        with (
            mock.patch.object(pre_push_clippy, "unlinted", return_value=[("abc", ["jaic"])]),
            mock.patch.object(pre_push_clippy, "stamp_file", return_value=Path("/nonexistent")),
            mock.patch("sys.stdin", io.StringIO(line)),
            mock.patch("sys.argv", ["x"]),
            mock.patch("subprocess.run") as run,
            mock.patch("sys.stderr", new_callable=io.StringIO) as err,
        ):
            self.assertEqual(pre_push_clippy.main(), 1)
        run.assert_not_called()
        self.assertIn("pre_push_clippy.py check", err.getvalue())


class LockTests(unittest.TestCase):
    def test_a_changed_manifest_needs_every_lock_file_up_to_date(self):
        def cargo(command, **_):
            stale = command[-1].endswith("fuzz/Cargo.toml")
            return (101, "error: cannot update the lock file x because --locked was passed") if stale else (0, "{}")

        errors = io.StringIO()
        with mock.patch.object(pre_push_clippy.dev, "run_captured", cargo), mock.patch("sys.stderr", errors):
            self.assertEqual(pre_push_clippy.lock_check({"crates/jaic-object/Cargo.toml"}), 1)
            self.assertEqual(pre_push_clippy.lock_check({"crates/jaic/src/lib.rs"}), 0)
        self.assertEqual(errors.getvalue(), "pre-push: fuzz/Cargo.lock is out of date; run `cargo metadata "
                         "--format-version 1 --manifest-path fuzz/Cargo.toml >/dev/null` and commit it\n")


class NativeProbeTests(unittest.TestCase):
    def test_a_probe_is_built_only_when_its_sources_changed(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "audio-native"
            probes = (("audio output", "audio-native", "tools/native_libs/audio_build_native.py", (), ("tools/native_libs/audio_native_plan.json",), None),)
            calls = []

            def run(command, **_):
                calls.append(command)
                return subprocess.CompletedProcess(command, 0)

            with mock.patch.object(pre_push_clippy, "NATIVE_PROBES", probes), \
                    mock.patch.object(pre_push_clippy, "cargo_target_dir", return_value=Path(tmp)), \
                    mock.patch("subprocess.run", side_effect=run):
                self.assertEqual(pre_push_clippy.native_probe_dirs([]), [out])
                self.assertEqual(pre_push_clippy.native_probe_dirs([]), [out])
            self.assertEqual(len(calls), 1)

    def test_a_failed_probe_build_stops_the_tests(self):
        with tempfile.TemporaryDirectory() as tmp:
            probes = (("audio output", "audio-native", "tools/native_libs/audio_build_native.py", (), ("tools/native_libs/audio_native_plan.json",), None),)
            failed = subprocess.CompletedProcess([], 1)
            with mock.patch.object(pre_push_clippy, "NATIVE_PROBES", probes), \
                    mock.patch.object(pre_push_clippy, "cargo_target_dir", return_value=Path(tmp)), \
                    mock.patch("subprocess.run", return_value=failed):
                self.assertIsNone(pre_push_clippy.native_probe_dirs([]))




class BindingProbeTests(unittest.TestCase):
    def probes(self, wanted):
        return (("binding probes", "x", "tools/native_libs/build_ci_native_bindings.py", ("--output", "{out}"), (), lambda roots: wanted),)

    def test_a_root_that_links_no_probe_builds_none(self):
        with mock.patch.object(pre_push_clippy, "NATIVE_PROBES", self.probes([])), mock.patch("subprocess.run") as run:
            self.assertEqual(pre_push_clippy.native_probe_dirs(["stdlib/Extensions/UI"]), [])
        run.assert_not_called()

    def test_only_the_probes_a_root_links_are_built_and_a_later_push_adds_to_them(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "native"
            calls = []

            def build(command, **_):
                calls.append(command)
                return subprocess.CompletedProcess(command, 0)

            for wanted, built in [(["lz4"], 1), (["lz4"], 1), (["stb_image"], 2), (["lz4", "stb_image"], 2)]:
                with mock.patch.object(pre_push_clippy, "NATIVE_PROBES", self.probes(wanted)), mock.patch.object(
                    pre_push_clippy, "output_dir", return_value=out
                ), mock.patch("subprocess.run", side_effect=build):
                    self.assertEqual(pre_push_clippy.native_probe_dirs([]), [out])
                self.assertEqual(len(calls), built)
            self.assertEqual([c for c in calls[-1] if not c.startswith("/")][-4:], ["--library", "lz4", "--library", "stb_image"])

    def test_a_root_is_checked_through_the_modules_it_imports(self):
        with tempfile.TemporaryDirectory() as tmp:
            stdlib = Path(tmp) / "stdlib"
            (stdlib / "App" / "tests").mkdir(parents=True)
            (stdlib / "Dep" / "tests").mkdir(parents=True)
            (stdlib / "App" / "module.jai").write_text('#import "Dep";\n', encoding="utf-8")
            (stdlib / "Dep" / "module.jai").write_text('lib :: #library,system "probe_a";\n', encoding="utf-8")
            (stdlib / "Dep" / "tests" / "t.jai").write_text('x :: #library,system "probe_b";\n', encoding="utf-8")
            (stdlib / "Other").mkdir()
            (stdlib / "Other" / "module.jai").write_text("main :: () {}\n", encoding="utf-8")
            names = {"probe_a", "probe_b"}
            with mock.patch.object(pre_push_clippy, "ROOT", Path(tmp)):
                self.assertEqual(pre_push_clippy.used_names(["stdlib/App"], names), {"probe_a"})
                self.assertEqual(pre_push_clippy.used_names(["stdlib/Dep"], names), {"probe_a", "probe_b"})
                self.assertEqual(pre_push_clippy.used_names(["stdlib/Other"], names), set())

    def test_the_ui_module_links_the_stb_and_lz4_probes_and_no_sdl_probe(self):
        used = pre_push_clippy.used_names(["stdlib/Extensions/UI"], pre_push_clippy.binding_probe_names())
        self.assertLessEqual({"stb_image", "lz4"}, used)
        self.assertFalse({name for name in used if name.startswith(("sdl", "rpmalloc", "binding_rpmalloc"))})


class ActionPinTests(unittest.TestCase):
    def test_only_an_added_or_changed_use_of_another_repository_needs_the_pin_check(self):
        diff = "+++ b/.github/workflows/ci.yml\n@@ -40 +40,2 @@\n"
        self.assertTrue(pre_push_clippy.adds_action_pins(diff + "+      - uses: actions/checkout@0123 # v4.2.0"))
        local = "+        uses: ./.github/actions/setup"
        self.assertFalse(pre_push_clippy.adds_action_pins(diff + local))
        self.assertFalse(pre_push_clippy.adds_action_pins(diff + "+      - uses: ./.github/actions/setup"))
        self.assertTrue(pre_push_clippy.adds_action_pins(diff + local + "\n+      - uses: actions/checkout@v4"))
        self.assertTrue(pre_push_clippy.adds_action_pins(diff + "+      - uses: .github/actions/setup"))
        self.assertFalse(pre_push_clippy.adds_action_pins(diff + "+        run: python3 tools/x.py"))
        self.assertFalse(pre_push_clippy.adds_action_pins(diff + "-      - uses: actions/checkout@0123 # v4.2.0"))
        self.assertFalse(pre_push_clippy.adds_action_pins(""))


class NativeLibraryTests(unittest.TestCase):
    def test_probe_folders_join_the_built_libraries_instead_of_replacing_them(self):
        from native_libs import build_native_libs

        with mock.patch.object(build_native_libs, "missing", return_value=[]), mock.patch.dict(
            "os.environ", {"JAIC_NATIVE_LIBS": "/given"}
        ):
            folders = pre_push_clippy.native_lib_folders([Path("/probes")])
        self.assertEqual(folders, [Path("/probes"), Path("/given"), build_native_libs.output_dir()])

    def test_a_library_that_is_not_built_names_the_command_that_builds_it(self):
        from native_libs import build_native_libs

        err = io.StringIO()
        with mock.patch.object(build_native_libs, "missing", return_value=["mbedtls"]), mock.patch("sys.stderr", err):
            self.assertIsNone(pre_push_clippy.native_lib_folders([]))
        self.assertIn("mbedtls", err.getvalue())
        self.assertIn("build_native_libs.py", err.getvalue())

    def test_a_probe_folder_without_a_matching_marker_is_rebuilt_from_scratch(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "native"
            out.mkdir()
            (out / "stale.o").write_text("", encoding="utf-8")
            probes = (("binding probes", "x", "tools/native_libs/build_ci_native_bindings.py", ("--output", "{out}"), (), None),)
            seen = []

            def build(command, **kwargs):
                seen.append(out.exists())
                return subprocess.CompletedProcess(command, 0)

            with mock.patch.object(pre_push_clippy, "NATIVE_PROBES", probes), mock.patch.object(
                pre_push_clippy, "output_dir", return_value=out
            ), mock.patch("subprocess.run", side_effect=build):
                self.assertEqual(pre_push_clippy.native_probe_dirs([]), [out])
        self.assertEqual(seen, [False])


if __name__ == "__main__":
    unittest.main()
