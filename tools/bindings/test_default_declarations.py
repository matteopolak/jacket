"""The text of `bindings/any` that tools/bindings/default_declarations.py writes from a built library."""

import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from bindings import default_declarations as defaults
from toolkit.repo import ROOT


class DefaultDeclarations(unittest.TestCase):
    def test_a_text_is_the_module_without_its_libraries(self):
        with tempfile.TemporaryDirectory() as folder:
            filled, out = Path(folder, "filled"), Path(folder, "out")
            for platform in ("linux-x64", "windows-x64"):
                module = filled / platform / "Extensions/Bindings/XxHash"
                module.mkdir(parents=True)
                (module / "module.jai").write_text('#load "declarations.jai";\n', encoding="utf-8")
                (module / "declarations.jai").write_text('libxxhash :: #library "libxxhash";\n', encoding="utf-8")
                (module / "LICENSE").write_text("terms\n", encoding="utf-8")
                (module / "libxxhash.a").write_bytes(b"\xff\x00")
                (module / "xxhash.c").write_text("int unit;\n", encoding="utf-8")
            texts = defaults.made("xxhash", filled)
            self.assertEqual(texts, {"LICENSE": "terms\n", "module.jai": '#load "declarations.jai";\n',
                                     "declarations.jai": 'libxxhash :: #library,system "xxhash070";\n'})
            # Each system writes its own files, and leaves those of the others alone.
            for system in ("linux", "windows"):
                (out / "declarations").mkdir(parents=True, exist_ok=True)
                (out / f"stale{'/windows' if system == 'windows' else ''}.jai").parent.mkdir(exist_ok=True)
                (out / f"stale{'/windows' if system == 'windows' else ''}.jai").write_text("", encoding="utf-8")
                mine = defaults.of_system(texts, system, ("windows",))
                defaults.write(out, mine, defaults.held(out, system, ("windows",)).keys() - mine.keys())
                self.assertEqual(defaults.held(out, system, ("windows",)), mine)
            self.assertEqual({path.relative_to(out).as_posix() for path in out.rglob("*") if path.is_file()},
                             {"LICENSE", "module.jai", "declarations.jai", "declarations/windows.jai"})
            (filled / "windows-x64/Extensions/Bindings/XxHash/LICENSE").write_text("others\n", encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "not the same for every platform"):
                defaults.made("xxhash", filled)

    def test_declarations_that_differ_by_system_are_loaded_by_the_target(self):
        with tempfile.TemporaryDirectory() as folder:
            filled = Path(folder)
            for platform in ("linux-x64", "macos-arm64", "windows-x64"):
                module = filled / platform / "Extensions/Bindings/GL"
                module.mkdir(parents=True)
                (module / "module.jai").write_text('// GL\n\n#load "declarations.jai";\n', encoding="utf-8")
                system = platform.split("-")[0]
                (module / "declarations.jai").write_text(f'lib :: #library,system "{system}";\n', encoding="utf-8")
            texts = defaults.made("gl", filled)
            self.assertEqual(sorted(texts), ["declarations/linux.jai", "declarations/macos.jai",
                                             "declarations/windows.jai", "module.jai"])
            self.assertEqual(texts["declarations/linux.jai"], 'lib :: #library,system "linux";\n')
            self.assertTrue(texts["module.jai"].endswith('} else {\n    #load "declarations/macos.jai";\n}\n'))

    def test_what_differs_by_cpu_is_written_once_for_each_cpu(self):
        with tempfile.TemporaryDirectory() as folder:
            filled = Path(folder)
            for platform, size in (("linux-x64", 8), ("linux-x86", 4), ("linux-ppc64", 8), ("wasm-wasm32", 4),
                                   ("wasm-wasm64", 8)):
                module = filled / platform / "Extensions/Bindings/XxHash"
                module.mkdir(parents=True)
                (module / "module.jai").write_text('#load "declarations.jai";\n', encoding="utf-8")
                (module / "declarations.jai").write_text(
                    f'lib :: #library "x";\nSIZE :: {size};\n', encoding="utf-8")
            texts = defaults.made("xxhash", filled)
            self.assertIn("#if ARCHITECTURE == .X86 {\n    SIZE :: 4;\n} else {\n    SIZE :: 8;\n}",
                          texts["declarations.jai"])
            self.assertIn("ARCHITECTURE == .WASM32", texts["declarations/wasm.jai"])
            module = defaults.of_system(texts, "linux", ("windows",))["module.jai"]
            self.assertTrue(module.startswith('#if OS == .WASM {\n    #load "declarations/wasm.jai";\n} else #if'), module)

    def test_each_text_is_of_the_version_that_native_libs_builds(self):
        for recipe, (library, _, _, linked) in defaults.LIBRARIES.items():
            # A linked library is the system's, whatever version the text is read from.
            if library is None or linked:
                continue
            with self.subTest(recipe):
                self.assertEqual(defaults.pinned_revision(library), defaults.source_revision(recipe))

    def test_the_repository_holds_the_text_of_each_listed_recipe_and_no_other(self):
        modules = {defaults.module_of(recipe) for recipe in defaults.LIBRARIES}
        self.assertEqual({path.name for path in (ROOT / defaults.DEFAULTS).iterdir()}, modules)


if __name__ == "__main__":
    unittest.main()
