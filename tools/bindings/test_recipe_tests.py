"""What the recipe tests select and which upstream release they call the newest."""

import contextlib
import io
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from bindings import recipe_tests as tests
from bindings import sdk_check
import toolkit  # noqa: F401 (stops with an install hint on a Python without `tomllib`)
import tomllib

RECIPES = ["lz4", "raylib"]


def recipe(name, tag, separator=""):
    return tests.Recipe(name, "url", tag, separator, [], ["linux"], False)


class Selection(unittest.TestCase):
    def test_a_recipe_file_or_its_program_selects_that_recipe(self):
        for path in ("tools/bindings/recipes/raylib.toml", "tools/bindings/recipes/tests/raylib.jai"):
            self.assertEqual(tests.affected([path], RECIPES), ["raylib"])

    def test_a_program_of_an_importing_module_selects_its_recipe(self):
        path = "tools/bindings/recipes/sdl3-audio/tests/sdl3-audio.jai"
        self.assertEqual(tests.affected([path], ["lz4", "sdl3"]), ["sdl3"])

    def test_a_module_that_imports_a_library_selects_its_recipe(self):
        self.assertEqual(tests.affected(["stdlib/Extensions/Audio/sdl.jai"], ["lz4", "sdl3"]), ["sdl3"])

    def test_a_recipe_runs_its_program_and_the_ones_of_the_modules_that_import_it(self):
        self.assertEqual([p.name for p in tests.programs("sdl3")],
                         ["sdl3.jai", "sdl3-audio-unavailable.jai", "sdl3-audio.jai", "sdl3-callbacks.jai",
                          "sdl3-entry.jai", "sdl3-headless.jai"])
        self.assertEqual([p.name for p in tests.programs("lz4")], ["lz4.jai"])

    def test_the_generator_and_the_build_code_select_every_recipe(self):
        for path in ("tools/bindings/generator/engine.jai", "stdlib/Bindings_Generator/module.jai",
                     "crates/jacket/src/recipe/compile.rs"):
            self.assertEqual(tests.affected([path], RECIPES), RECIPES)

    def test_other_files_select_nothing(self):
        self.assertEqual(tests.affected(["docs/tools/recipes.md", "tools/bindings/sources.py"], RECIPES), [])


class Coverage(unittest.TestCase):
    """The stdlib's coverage run builds a library only a test program of a recipe can reach, and runs that program."""

    def test_it_runs_the_programs_of_each_module_that_imports_a_library_it_can_build(self):
        script = (tests.ROOT / "tools/ci/stdlib_coverage.sh").read_text(encoding="utf-8")
        for name, folders in tests.IMPORTERS.items():
            if "linux" not in tests.load(name).systems:
                continue
            for folder in folders:
                module = folder.removeprefix("stdlib/").rstrip("/")
                importing = [path for path in tests.programs(name) if f'"{module}"' in path.read_text(encoding="utf-8")]
                self.assertTrue(importing, f"no program imports {module}")
                self.assertIn(f"recipe_tests.py {name} --fill bindings", script)
                for path in importing:
                    self.assertIn(f"--path {path.parent.parent.relative_to(tests.ROOT).as_posix()}", script)


class Targets(unittest.TestCase):
    def test_only_a_library_of_the_system_is_checked_for_targets_that_are_not_this_machine(self):
        self.assertEqual(tests.load("metal").targets, [*tests.TARGETS["macos"], *tests.TARGETS["ios"]])
        self.assertEqual(tests.load("lz4").targets, [])


class Licences(unittest.TestCase):
    def test_a_module_without_the_text_of_its_library_is_refused(self):
        library = tests.Recipe("x", "url", "v{version}", "", [], ["linux"], False, ("lib/LICENSE",))
        with tempfile.TemporaryDirectory() as folder:
            module = Path(folder)
            with self.assertRaisesRegex(tests.Failed, "no lib-LICENSE"):
                tests.check_licenses(library, module)
            (module / "lib-LICENSE").write_text("  \n", encoding="utf-8")
            with self.assertRaises(tests.Failed):
                tests.check_licenses(library, module)
            (module / "lib-LICENSE").write_text("Permission is granted", encoding="utf-8")
            tests.check_licenses(library, module)

    def test_every_recipe_names_the_licence_of_its_library(self):
        for name in tests.names():
            text = (tests.RECIPES / f"{name}.toml").read_text(encoding="utf-8")
            self.assertTrue(tests.load(name).license or "notices" in text, name)


class Systems(unittest.TestCase):
    def test_a_library_is_tested_where_it_builds_and_a_library_of_the_system_everywhere(self):
        built = recipe("lz4", "v{version}")
        self.assertTrue(built.tested_on("linux"))
        self.assertFalse(built.tested_on("windows"))
        built.of_system = True
        self.assertTrue(built.tested_on("windows"))

    def test_a_recipe_that_does_not_build_here_is_named_and_nothing_is_run(self):
        with mock.patch.object(tests, "HOST", "windows"), mock.patch.object(tests, "test_version") as ran, \
                mock.patch.object(sys, "argv", ["recipe_tests.py", "mimalloc", "--jacket", "jacket"]), \
                contextlib.redirect_stdout(io.StringIO()) as said:
            self.assertEqual(tests.main(), 0)
        ran.assert_not_called()
        self.assertIn("mimalloc: does not build for windows", said.getvalue())


class Sdk(unittest.TestCase):
    DECLARATIONS = '#assert(size_of(A) == 8);\n#assert(align_of(A) == 8);\n#assert(size_of(New) == 4);\n'

    def check(self, *errors):
        said, sources = iter(errors), []

        def compiled(source, target):
            sources.append(source.read_text(encoding="utf-8"))
            return next(said)

        with tempfile.TemporaryDirectory() as folder:
            result = sdk_check.check_records(Path("x.sdk.mm"), self.DECLARATIONS, "arm64-apple-ios16.0", Path(folder), compiled)
        return result, sources

    def test_a_record_the_sdk_lacks_is_named_and_the_others_are_checked(self):
        said, sources = self.check("error: use of undeclared identifier 'New'", "")
        self.assertIn("1 records", said)
        self.assertIn("lacks New", said)
        self.assertIn("static_assert(alignof(A) == 8", sources[1])
        self.assertNotIn("New", sources[1])

    def test_a_record_the_sdk_names_without_members_is_named_and_the_others_are_checked(self):
        said, sources = self.check("error: invalid application of 'sizeof' to an incomplete type 'New'", "")
        self.assertIn("1 records", said)
        self.assertIn("names New without members", said)
        self.assertNotIn("lacks", said)
        self.assertIn("static_assert(alignof(A) == 8", sources[1])
        self.assertNotIn("New", sources[1])

    def test_a_record_laid_out_otherwise_is_an_error(self):
        with self.assertRaisesRegex(ValueError, "align_of"):
            self.check("", 'error: static assertion failed: align_of(A)')

    def test_an_sdk_with_none_of_the_records_is_an_error(self):
        with self.assertRaisesRegex(ValueError, "none of the records"):
            self.check("use of undeclared identifier 'New'\nuse of undeclared identifier 'A'", "")

    def test_the_metal_recipe_is_read_with_the_sdk_when_its_table_is_gone(self):
        text = (tests.RECIPES / "metal.toml").read_text(encoding="utf-8")
        stand_in = (tests.RECIPES / "metal.system.h").read_text(encoding="utf-8")
        cut = tomllib.loads(sdk_check.with_sdk_headers(text, stand_in))
        whole = tomllib.loads(text)
        del whole["bindings"]["system-headers"]
        # An SDK older than the headers lacks these, and the headers then give Foundation's constants other names.
        whole["bindings"]["defines"] += ["__MAC_15_0=150000", "__MAC_26_0=260000"]
        self.assertEqual(cut, whole)


class Newest(unittest.TestCase):
    def test_releases_are_ordered_by_number_and_other_tags_are_not_releases(self):
        lz4 = recipe("lz4", "v{version}")
        tags = ["v1.9.4", "v1.10.0", "v1.11.0-rc1", "r131", "nightly"]
        self.assertEqual(tests.newest_release(lz4, lambda url, request: tags), "1.10.0")

    def test_a_separator_in_the_tag_is_a_dot_in_the_version(self):
        library = recipe("x", "release_{version}", "_")
        self.assertEqual(tests.newest_release(library, lambda url, request: ["release_2_0", "release_1_9"]), "2.0")

    def test_a_tag_that_writes_the_version_twice_names_one_version(self):
        library = recipe("x", "release/x_macOS{version}_iOS{version}")
        tags = ["release/x_macOS27_iOS27", "release/x_macOS27.0.1_iOS27.0.1", "release/x_macOS28_iOS29"]
        self.assertEqual(tests.newest_release(library, lambda url, request: tags), "27.0.1")

    def test_no_release_tag_is_a_failed_lookup(self):
        library = recipe("x", "v{version}")
        with self.assertRaises(LookupError):
            tests.newest_release(library, lambda url, request: ["nightly"])

    def test_every_recipe_has_a_test_program(self):
        for name in tests.names():
            self.assertTrue((tests.RECIPES / "tests" / f"{name}.jai").is_file(), name)
            self.assertTrue(tests.load(name).versions, name)

    def test_an_upstream_that_cannot_be_read_is_named_and_does_not_fail_the_run(self):
        def lookup(recipe):
            if recipe.name == "lz4":
                raise LookupError("no route to host")
            return recipe.versions[-1]

        out = io.StringIO()
        with mock.patch.object(tests, "newest_release", lookup), mock.patch("sys.argv", ["recipe_tests.py", "--new"]), \
                mock.patch.dict(os.environ, {"GITHUB_STEP_SUMMARY": ""}), contextlib.redirect_stdout(out):
            self.assertEqual(tests.main(), 0)
        self.assertIn("lz4: upstream not read: no route to host", out.getvalue())
        self.assertIn("raylib:", out.getvalue())


if __name__ == "__main__":
    unittest.main()
