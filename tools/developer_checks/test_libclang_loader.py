"""The generator's helper library loads the machine's libclang when it is first used, and says what to install."""

import os
import platform
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.repo import ROOT

SOURCE = ROOT / "stdlib/internal/developer-tools/generator-platform-native.c"
DECLARATIONS = ROOT / "stdlib/internal/bindings/clang-c"
SUFFIX = {"Darwin": "dylib", "Windows": "dll"}.get(platform.system(), "so")
CREATE = "import ctypes, sys; ctypes.CDLL(sys.argv[1]).clang_createIndex(0, 0); print('created')"
# The first calls of the program: one that takes no libclang object, then others from several threads at once.
FIRST_CALLS = """
import ctypes, sys, threading
helper = ctypes.CDLL(sys.argv[1])
options = helper.clang_defaultEditingTranslationUnitOptions()
together = threading.Barrier(8)
made = []
def create():
    together.wait()
    made.append(helper.clang_createIndex(0, 0))
threads = [threading.Thread(target=create) for _ in range(8)]
for thread in threads: thread.start()
for thread in threads: thread.join()
print(options, len(made))
"""
# Which of the functions the module declares the helper does not have.
MISSING = """
import ctypes, sys
helper = ctypes.CDLL(sys.argv[1])
print([name for name in {declared} if not hasattr(helper, name)])
"""
# The path of the libclang in use, loaded by asking when nothing has been called.
NAMES = """
import ctypes, sys
helper = ctypes.CDLL(sys.argv[1])
helper.gp_libclang_path.restype = ctypes.c_char_p
print(helper.gp_libclang_path().decode())
"""
# A libclang that says it is SAID and has nothing else.
OLD = """
typedef struct { const void *data; unsigned flags; } CXString;
CXString clang_getClangVersion(void) { CXString said = {SAID, 0}; return said; }
const char *clang_getCString(CXString text) { return text.data; }
void clang_disposeString(CXString text) { (void)text; }
"""


class Loader(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.clang = shutil.which("clang")
        for name in ("LLVM_SYS_231_PREFIX", "LLVM_PREFIX"):
            prefix = os.environ.get(name)
            if prefix and (found := shutil.which("clang", path=str(Path(prefix) / "bin"))):
                cls.clang = found
        if not cls.clang:
            raise unittest.SkipTest("no clang to build the helper with")
        cls.folder = tempfile.TemporaryDirectory()
        cls.helper = Path(cls.folder.name) / f"libgenerator_platform.{SUFFIX}"
        flags = {"Darwin": ["-dynamiclib"], "Windows": ["-shared"]}.get(platform.system(), ["-shared", "-fPIC"])
        libraries = ["-ldl"] if platform.system() == "Linux" else []
        subprocess.run([cls.clang, "-std=c11", "-O2", "-Wall", "-Wextra", "-Werror", *flags, str(SOURCE),
                        "-o", str(cls.helper), *libraries], check=True)

    @classmethod
    def tearDownClass(cls):
        cls.folder.cleanup()

    def create_index(self, script=CREATE, **environment):
        kept = {k: v for k, v in os.environ.items() if k not in ("LLVM_SYS_231_PREFIX", "LLVM_PREFIX")}
        return subprocess.run([sys.executable, "-c", script, str(self.helper)], capture_output=True, text=True, encoding="utf-8",
                              env={**kept, **environment})

    def test_every_function_the_module_declares_is_forwarded(self):
        declared = set()
        for name in ("declarations.jai", "declarations-public.jai"):
            text = (DECLARATIONS / name).read_text(encoding="utf-8")
            declared |= set(re.findall(r"^ *(clang_\w+) ::.*#foreign libclang;", text, re.M))
            self.assertNotIn("clang-bindings/clang", text)
        # In a process of its own: Windows does not delete a library that is still loaded.
        done = self.create_index(MISSING.format(declared=sorted(declared)))
        self.assertEqual((done.returncode, done.stdout), (0, "[]\n"), done.stderr)

    def test_it_names_the_libclang_it_loaded(self):
        prefix = Path(self.clang).resolve().parent.parent
        done = self.create_index(NAMES, LLVM_PREFIX=str(prefix))
        self.assertEqual(done.returncode, 0, done.stderr)
        named = Path(done.stdout.strip())
        self.assertTrue(named.name.startswith("libclang"), done.stdout)
        self.assertTrue(named.is_file() and named.is_relative_to(prefix), done.stdout)

    def test_it_loads_the_named_install(self):
        done = self.create_index(LLVM_PREFIX=str(Path(self.clang).resolve().parent.parent))
        self.assertEqual((done.returncode, done.stdout), (0, "created\n"), done.stderr)

    def test_any_function_can_be_the_first_one_called_and_threads_can_call_together(self):
        done = self.create_index(FIRST_CALLS, LLVM_PREFIX=str(Path(self.clang).resolve().parent.parent))
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertRegex(done.stdout, r"^\d+ 8\n$")

    def test_an_install_in_a_folder_with_any_name_is_loaded(self):
        prefix = Path(self.clang).resolve().parent.parent
        with tempfile.TemporaryDirectory() as folder:
            # Outside the code page of an English Windows.
            named = Path(folder) / "LLVM \u65e5\u672c \u0394"
            if platform.system() == "Windows":
                import _winapi
                _winapi.CreateJunction(str(prefix), str(named))
            else:
                named.symlink_to(prefix, target_is_directory=True)
            done = self.create_index(LLVM_PREFIX=str(named))
        self.assertEqual((done.returncode, done.stdout), (0, "created\n"), done.stderr)

    def test_a_named_install_without_it_is_the_error(self):
        with tempfile.TemporaryDirectory() as empty:
            done = self.create_index(LLVM_PREFIX=empty)
        library = {"dylib": "libclang.dylib", "dll": "libclang.dll"}.get(SUFFIX, "libclang.so")
        self.assertEqual(done.returncode, 1, done.stdout)
        self.assertIn(f"LLVM_PREFIX names `{empty}`, which has no {library} with a clang beside it\nnote: point "
                      "LLVM_PREFIX at an LLVM or Xcode toolchain's `usr` folder that has both, or unset it",
                      done.stderr)

    @unittest.skipUnless(platform.system() == "Linux", "Linux looks on PATH")
    def test_without_clang_on_path_it_says_what_to_install(self):
        with tempfile.TemporaryDirectory() as tools:
            (Path(tools) / "apt-get").write_text("#!/bin/sh\n", encoding="utf-8")
            os.chmod(Path(tools) / "apt-get", 0o755)
            done = self.create_index(PATH=tools)
        self.assertEqual(done.returncode, 1, done.stdout)
        self.assertIn("there is no `clang` on PATH\nnote: install libclang", done.stderr)
        self.assertIn("LLVM 18 or newer", done.stderr)

    @unittest.skipIf(platform.system() == "Windows", "the stand-in is built with a Unix command line")
    def test_an_old_one_says_which_version_is_needed(self):
        for said, needed in (("Ubuntu clang version 17.0.6", "version 17, and 18"),
                             ("Apple clang version 16.0.0 (clang-1600.0.26.6)", "Apple clang 16, and 17")):
            with self.subTest(said), tempfile.TemporaryDirectory() as folder:
                prefix = Path(folder)
                (prefix / "bin").mkdir()
                (prefix / "lib").mkdir()
                (prefix / "bin/clang").write_text("", encoding="utf-8")
                (prefix / "old.c").write_text(OLD, encoding="utf-8")
                subprocess.run([self.clang, "-shared", "-fPIC", f'-DSAID="{said}"', str(prefix / "old.c"),
                                "-o", str(prefix / f"lib/libclang.{SUFFIX}")], check=True)
                done = self.create_index(LLVM_PREFIX=folder)
                self.assertEqual(done.returncode, 1, done.stdout)
                self.assertIn(f"libclang in {folder}/lib is {needed} or newer is needed", done.stderr)


if __name__ == "__main__":
    unittest.main()
