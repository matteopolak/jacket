import re
import unittest

from toolkit.repo import ROOT

STDLIB = ROOT / "stdlib"
PARTS = STDLIB / "internal/bindings/windows-api"

IMPORT = re.compile(r'^\s*(?:#if [^{]*? |else )?(\w+) :: #import "internal/bindings/windows-api/([\w-]+)";', re.M)
LOAD = re.compile(r'#load "([^"]+)"')
# The parts of the declarations that the code every program loads may import: the rest is parsed only by the
# programs that name it.
ALWAYS_LOADED_PARTS = {"types", "enums", "kernel", "shell-api"}
ALWAYS_LOADED = [
    "Basic",
    "Runtime_Support",
    "internal/files",
    "internal/runtime",
    "internal/time",
]


def library_files():
    """The files of the library that import a part, with the alias and the part of each import."""
    for file in STDLIB.rglob("*.jai"):
        relative = file.relative_to(STDLIB)
        if relative.parts[:3] == ("internal", "bindings", "windows-api") or "tests" in relative.parts:
            continue
        found = IMPORT.findall(file.read_text(encoding="utf-8"))
        if found:
            yield file, found


def module_text(file):
    """The text of `file`, the other files of its folder and the files they `#load`: what an import at module scope
    can be named in."""
    texts = {}

    def visit(path):
        if path in texts or not path.is_file():
            return
        texts[path] = path.read_text(encoding="utf-8")
        for name in LOAD.findall(texts[path]):
            visit((path.parent / name).resolve())

    for path in [*file.parent.glob("*.jai"), file]:
        visit(path)

    return "".join(texts.values())


class WindowsParts(unittest.TestCase):
    """The Windows declarations are parts (`internal/bindings/windows-api/<part>`), and the modules every program loads
    import just the parts they name."""

    def test_the_umbrella_imports_every_part(self):
        imported = set(re.findall(r'#import "internal/bindings/windows-api/([\w-]+)"', (PARTS / "module.jai").read_text(encoding="utf-8")))
        self.assertEqual(imported, {folder.name for folder in PARTS.iterdir() if folder.is_dir()})

    def test_every_part_loads_its_generated_file(self):
        for folder in PARTS.iterdir():
            if folder.is_dir():
                with self.subTest(part=folder.name):
                    self.assertIn('#load "declarations/windows.jai";', (folder / "module.jai").read_text(encoding="utf-8"))
                    self.assertTrue((folder / "declarations/windows.jai").is_file())

    def test_a_library_module_names_something_of_each_part_it_imports(self):
        for file, imports in library_files():
            # An import at module scope is used by the other files of the module.
            text = module_text(file)
            for alias, part in imports:
                with self.subTest(file=str(file.relative_to(ROOT)), part=part):
                    self.assertRegex(text, rf"\b{alias}\.", f"{alias} (the {part} part) is never named")

    def test_the_modules_every_program_loads_import_only_the_small_parts(self):
        # Basic, the runtime and the files are in every program's prelude: one of them importing the windowing or the
        # COM declarations would make every program parse them.
        for folder in ALWAYS_LOADED:
            for file in (STDLIB / folder).rglob("*.jai"):
                if "tests" in file.relative_to(STDLIB).parts:
                    continue
                text = file.read_text(encoding="utf-8")
                self.assertNotIn('#import "internal/bindings/windows-api";', text, str(file.relative_to(ROOT)))
                for _, part in IMPORT.findall(text):
                    with self.subTest(file=str(file.relative_to(ROOT)), part=part):
                        self.assertIn(part, ALWAYS_LOADED_PARTS)

    def test_file_and_system_import_no_large_part(self):
        # They need three calls of the shell and COM headers, which the `profile` part holds: `com` and `user` are
        # 40 000 lines that every program using `File` or `System` would parse.
        for folder in ["File", "System"]:
            for file in (STDLIB / folder).rglob("*.jai"):
                if "tests" in file.relative_to(STDLIB).parts:
                    continue
                for _, part in IMPORT.findall(file.read_text(encoding="utf-8")):
                    with self.subTest(file=str(file.relative_to(ROOT)), part=part):
                        self.assertNotIn(part, {"com", "user", "gdi", "devices", "network", "crypto"})

    def test_the_profile_part_holds_the_calls_the_library_makes_for_user_folders(self):
        text = (PARTS / "profile/declarations/windows.jai").read_text(encoding="utf-8")
        for name in ["CoTaskMemFree", "SHGetKnownFolderPath", "GetUserProfileDirectoryW"]:
            self.assertRegex(text, rf"(?m)^{name} ::", name)


if __name__ == "__main__":
    unittest.main()
