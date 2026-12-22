"""What the recipe tests select and which upstream release they call the newest."""

import contextlib
import io
import os
import sys
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from bindings import recipe_tests as tests

RECIPES = ["lz4", "raylib"]


class Selection(unittest.TestCase):
    def test_a_recipe_file_or_its_program_selects_that_recipe(self):
        for path in ("tools/bindings/recipes/raylib.toml", "tools/bindings/recipes/tests/raylib.jai"):
            self.assertEqual(tests.affected([path], RECIPES), ["raylib"])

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


class Newest(unittest.TestCase):
    def test_releases_are_ordered_by_number_and_other_tags_are_not_releases(self):
        recipe = tests.Recipe("lz4", "url", "v{version}", "", [])
        tags = ["v1.9.4", "v1.10.0", "v1.11.0-rc1", "r131", "nightly"]
        self.assertEqual(tests.newest_release(recipe, lambda url, request: tags), "1.10.0")

    def test_a_separator_in_the_tag_is_a_dot_in_the_version(self):
        recipe = tests.Recipe("x", "url", "release_{version}", "_", [])
        self.assertEqual(tests.newest_release(recipe, lambda url, request: ["release_2_0", "release_1_9"]), "2.0")

    def test_no_release_tag_is_a_failed_lookup(self):
        recipe = tests.Recipe("x", "url", "v{version}", "", [])
        with self.assertRaises(LookupError):
            tests.newest_release(recipe, lambda url, request: ["nightly"])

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
