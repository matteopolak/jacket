import tempfile
import unittest
from pathlib import Path

from generators import generate_library_docs as libraries
from toolkit.repo import ROOT

PAGE = f"# Libraries\n\nProse.\n\n{libraries.HEADER}| old |\n\nMore prose.\n\n{libraries.WEB}old.\n\nThe end.\n"


def recipe(module, description="Does things", systems=None):
    found = {"module": module, "description": description, "source": {"repository": f"https://example.com/{module}"}}
    return found if systems is None else {**found, "systems": systems}


class LibraryDocsTests(unittest.TestCase):
    def test_a_row_names_the_library_its_import_and_the_default_systems(self):
        self.assertEqual(
            libraries.table([("sdl3", recipe("SDL3", "Windows | input"))]),
            libraries.HEADER + "| [`sdl3`](https://example.com/SDL3) | `SDL3` | Windows \\| input | macOS, Linux, Windows |\n",
        )

    def test_systems_are_in_the_pages_order_and_an_unknown_one_stops(self):
        self.assertEqual(libraries.systems("a", recipe("A", systems=["wasm", "ios", "macos"])), ["macos", "ios", "wasm"])
        with self.assertRaisesRegex(SystemExit, "a: name the system beos"):
            libraries.systems("a", recipe("A", systems=["beos"]))

    def test_the_web_line_lists_the_recipes_that_build_for_wasm(self):
        web = [(name, recipe(name.upper(), systems=["wasm"])) for name in "abc"]
        desktop = ("d", recipe("D"))
        self.assertEqual(libraries.web_line([*web, desktop]), libraries.WEB + "`a`, `b` and `c`.\n")
        self.assertEqual(libraries.web_line([web[0], desktop]), libraries.WEB + "`a`.\n")
        self.assertEqual(libraries.web_line([desktop]), libraries.WEB + "none yet.\n")

    def test_render_replaces_both_parts_and_keeps_the_prose(self):
        found = [("a", recipe("A", systems=["wasm"]))]
        new = libraries.render(PAGE, found)
        self.assertEqual(new, PAGE.replace(f"{libraries.HEADER}| old |\n", libraries.table(found)).replace(f"{libraries.WEB}old.\n", libraries.web_line(found)))
        self.assertEqual(libraries.render(new, found), new)

    def test_a_page_without_a_part_stops(self):
        with self.assertRaisesRegex(SystemExit, "found 0"):
            libraries.render("# Libraries\n", [("a", recipe("A"))])

    def test_a_folder_without_recipes_stops(self):
        with tempfile.TemporaryDirectory() as folder, self.assertRaisesRegex(SystemExit, "no recipes"):
            libraries.recipes(Path(folder))

    def test_every_shipped_recipe_has_a_row(self):
        found = libraries.recipes(ROOT / libraries.RECIPES)
        page = (ROOT / libraries.OUTPUTS[0]).read_text(encoding="utf-8")
        self.assertEqual([name for name, _ in found if f"| [`{name}`](" not in page], [])
