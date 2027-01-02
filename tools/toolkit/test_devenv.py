import os
import tempfile
import unittest
from pathlib import Path

from toolkit import devenv, llvm

VAR = llvm.sys_prefix_var()
TRIPLE = "x86_64-pc-windows-msvc"
FLAGS = "CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS"
CRT = "-C target-feature=+crt-static"


def windows(environ, prefix=Path("C:/cache/llvm")):
    return devenv.changes(environ, "windows", TRIPLE, prefix)


class Windows(unittest.TestCase):
    def test_a_clean_environment_gets_the_llvm_the_target_and_the_static_runtime(self):
        changed = windows({"PATH": "p"})
        self.assertEqual(changed[VAR], "C:/cache/llvm")
        self.assertEqual(changed["LLVM_PREFIX"], "C:/cache/llvm")
        self.assertEqual(changed["CARGO_BUILD_TARGET"], TRIPLE)
        self.assertEqual(changed[FLAGS], CRT)
        self.assertEqual(changed["RUSTDOCFLAGS"], CRT)

    def test_what_the_person_set_wins(self):
        changed = windows({VAR: "D:/llvm", "LLVM_PREFIX": "D:/llvm", "CARGO_BUILD_TARGET": "aarch64-pc-windows-msvc"},
                          Path("D:/llvm"))
        self.assertNotIn(VAR, changed)
        self.assertNotIn("CARGO_BUILD_TARGET", changed)
        self.assertEqual(changed["CARGO_TARGET_AARCH64_PC_WINDOWS_MSVC_RUSTFLAGS"], CRT)

    def test_their_flags_are_kept_and_rustflags_takes_the_runtime_flag_when_set(self):
        self.assertEqual(windows({FLAGS: "-C debuginfo=0"})[FLAGS], f"-C debuginfo=0 {CRT}")
        changed = windows({"RUSTFLAGS": "-C debuginfo=0"})
        self.assertEqual(changed["RUSTFLAGS"], f"-C debuginfo=0 {CRT}")
        self.assertNotIn(FLAGS, changed)
        # A flag that already says something about the runtime is left alone: the build script judges it.
        self.assertNotIn(FLAGS, windows({FLAGS: "-C target-feature=-crt-static"}))

    def test_applying_twice_changes_nothing_more(self):
        environ = {"PATH": "p"}
        environ.update(windows(environ))
        self.assertEqual(windows(environ), {})

    def test_the_llvm_tools_go_first_on_path_once_they_exist(self):
        with tempfile.TemporaryDirectory() as tmp:
            prefix = Path(tmp)
            self.assertNotIn(str(prefix / "bin"), windows({"PATH": "p"}, prefix)["PATH"])
            (prefix / "bin").mkdir()
            path = windows({"PATH": "p"}, prefix)["PATH"].split(os.pathsep)
            self.assertEqual((path[0], path[-1]), (str(prefix / "bin"), "p"))

    def test_the_standard_librarys_dlls_are_on_path(self):
        path = windows({"PATH": "p"})["PATH"].split(os.pathsep)
        for folder in devenv.DLL_FOLDERS:
            self.assertIn(str(devenv.ROOT / folder), path)

    def test_a_gnu_target_gets_no_msvc_flags(self):
        changed = windows({"CARGO_BUILD_TARGET": "x86_64-pc-windows-gnu"})
        self.assertFalse([name for name in changed if "FLAGS" in name])


class Unix(unittest.TestCase):
    def test_only_the_llvm_variables(self):
        changed = devenv.changes({"PATH": "p"}, "linux", "x86_64-unknown-linux-gnu", Path("/usr/lib/llvm-23"))
        self.assertEqual(changed, {VAR: "/usr/lib/llvm-23", "LLVM_PREFIX": "/usr/lib/llvm-23"})

    def test_llvm_prefix_alone_also_names_the_llvm_sys_variable(self):
        changed = devenv.changes({"LLVM_PREFIX": "/opt/l"}, "linux", "t", Path("/opt/l"))
        self.assertEqual(changed, {VAR: "/opt/l"})

    def test_nothing_found_sets_nothing(self):
        self.assertEqual(devenv.changes({}, "macos", "aarch64-apple-darwin", None), {})


class Discovery(unittest.TestCase):
    def test_a_set_variable_is_the_answer(self):
        self.assertEqual(devenv.llvm_prefix({VAR: "/a", "LLVM_PREFIX": "/b"}, "linux", "x64"), Path("/a"))
        self.assertEqual(devenv.llvm_prefix({"LLVM_PREFIX": "/b"}, "linux", "x64"), Path("/b"))

    def test_windows_names_the_cache_folder_even_before_setup(self):
        # llvm-sys then finds no LLVM there and stops, instead of taking another one from PATH.
        with tempfile.TemporaryDirectory() as tmp:
            prefix = devenv.llvm_prefix({"JACKET_CACHE_DIR": tmp}, "windows", "x64")
            self.assertTrue(prefix.is_relative_to(tmp))
            self.assertFalse(prefix.exists())


if __name__ == "__main__":
    unittest.main()
