import re
import unittest

from toolkit.repo import ROOT

STDLIB = ROOT / "stdlib"
PARTS = STDLIB / "internal/bindings/posix"

IMPORT = re.compile(r'^\s*(?:#if [^{]*? |else )?(\w+) :: #import "internal/bindings/posix/([\w-]+)";', re.M)
# The parts of the declarations that the code every program loads may import: the rest is parsed only by the
# programs that name it.
ALWAYS_LOADED_PARTS = {"errno", "files", "mach_semaphore", "memory", "threads", "time", "types"}
ALWAYS_LOADED = [
    "Basic",
    "Shared_Memory_Channel",
    "Unmapping_Allocator",
    "internal/allocation",
    "internal/thread",
]
# The `#if MEMORY_DEBUGGER { ... }` of Basic: what it loads is parsed only by a program that turns the debugger on.
DEBUGGER_LOADS = re.compile(r"^#if MEMORY_DEBUGGER \{\n(.*?)^\}", re.M | re.S)


def debugger_files():
    """The files of Basic that only its memory debugger loads."""
    text = (STDLIB / "Basic/module.jai").read_text(encoding="utf-8")
    loads = re.compile(r'#load "([^"]+)";')
    block = DEBUGGER_LOADS.search(text)
    return {STDLIB / "Basic" / name for name in set(loads.findall(block[1])) - set(loads.findall(text.replace(block[0], "")))}


def library_files():
    """The files of the library that import a part, with the alias and the part of each import."""
    for file in STDLIB.rglob("*.jai"):
        relative = file.relative_to(STDLIB)
        if relative.parts[:3] == ("internal", "bindings", "posix") or "tests" in relative.parts:
            continue
        found = IMPORT.findall(file.read_text(encoding="utf-8"))
        if found:
            yield file, found


class PosixParts(unittest.TestCase):
    """The POSIX declarations are parts (`internal/bindings/posix/<part>`), and each library module imports just the
    parts it names."""

    def test_posix_imports_every_part(self):
        imported = set(re.findall(r'#import "internal/bindings/posix/([\w-]+)"', (STDLIB / "POSIX/module.jai").read_text(encoding="utf-8")))
        self.assertEqual(imported, {folder.name for folder in PARTS.iterdir() if folder.is_dir()})

    def test_a_library_module_names_something_of_each_part_it_imports(self):
        for file, imports in library_files():
            # An import at module scope is used by the other files of the module.
            text = "".join(sibling.read_text(encoding="utf-8") for sibling in file.parent.glob("*.jai"))
            for alias, part in imports:
                with self.subTest(file=str(file.relative_to(ROOT)), part=part):
                    self.assertRegex(text, rf"\b{alias}\.", f"{alias} (the {part} part) is never named")

    def test_the_parts_every_program_loads_leave_out_the_system_call_numbers(self):
        # `SYS_` and `__NR_` are about 80 KB on Linux that only code making raw system calls needs.
        for part in sorted(ALWAYS_LOADED_PARTS):
            for file in (PARTS / part).rglob("*.jai"):
                with self.subTest(file=str(file.relative_to(ROOT))):
                    text = file.read_text(encoding="utf-8")
                    self.assertNotIn("bindings/posix/syscalls", text)
                    self.assertNotRegex(text, r"\b(?:SYS_|__NR_)\w")

    def test_the_modules_every_program_loads_import_only_the_small_parts(self):
        # Basic, the allocators and the threads are in every program's prelude: one of them importing the sockets or
        # the files of another system would make every program parse them.
        asked_for = debugger_files()
        self.assertIn(STDLIB / "Basic/visualization.jai", asked_for)
        for folder in ALWAYS_LOADED:
            for file in (STDLIB / folder).rglob("*.jai"):
                if "tests" in file.relative_to(STDLIB).parts or file in asked_for:
                    continue
                for _, part in IMPORT.findall(file.read_text(encoding="utf-8")):
                    with self.subTest(file=str(file.relative_to(ROOT)), part=part):
                        self.assertIn(part, ALWAYS_LOADED_PARTS)

    def test_the_platform_part_holds_the_queries_the_small_modules_make(self):
        # Each is declared by the system headers of one or more systems, and no other part declares it.
        expected = {
            "macos": {"sysctlbyname", "getentropy", "_NSGetExecutablePath", "_NSGetEnviron"},
            "ios": {"sysctlbyname", "_NSGetExecutablePath", "_NSGetEnviron"},
            "linux": {"getauxval", "getentropy"},
            "android": {"getauxval"},
        }
        for system, names in expected.items():
            text = (PARTS / "platform/declarations" / f"{system}.jai").read_text(encoding="utf-8")
            for name in names:
                with self.subTest(system=system, name=name):
                    self.assertRegex(text, rf"(?m)^\s*{name} ::")

    def test_the_c_library_facade_declares_none_of_the_platform_queries(self):
        text = (STDLIB / "internal/libc/module.jai").read_text(encoding="utf-8")
        for name in ["sysctlbyname", "getauxval", "getentropy", "_NSGetExecutablePath", "_NSGetEnviron"]:
            with self.subTest(name=name):
                self.assertNotIn(f'"{name}"', text)

    def test_the_mach_semaphore_part_holds_what_the_thread_module_calls(self):
        for system in ("macos", "ios"):
            text = (PARTS / "mach_semaphore/declarations" / f"{system}.jai").read_text(encoding="utf-8")
            for name in ("semaphore_create", "semaphore_destroy", "SYNC_POLICY_FIFO", "mach_task_self_"):
                with self.subTest(system=system, name=name):
                    self.assertRegex(text, rf"(?m)^{name}(?: ::|:)")

    def test_the_thread_module_imports_the_mach_semaphore_part_and_not_the_whole_mach_part(self):
        for file in [STDLIB / "internal/thread/native-macos.jai", STDLIB / "internal/thread/synchronization.jai"]:
            text = file.read_text(encoding="utf-8")
            with self.subTest(file=str(file.relative_to(ROOT))):
                self.assertNotIn('"internal/bindings/posix/mach"', text)

    def test_the_modules_that_query_the_platform_import_its_part_and_not_system(self):
        for file in [
            STDLIB / "Extensions/SIMD/cpu.jai",
            STDLIB / "internal/crypto/random.jai",
            STDLIB / "System/unix.jai",
            STDLIB / "Process/module.jai",
        ]:
            text = file.read_text(encoding="utf-8")
            with self.subTest(file=str(file.relative_to(ROOT))):
                self.assertIn('"internal/bindings/posix/platform"', text)
                self.assertNotIn('"internal/bindings/posix/system"', text)


if __name__ == "__main__":
    unittest.main()
