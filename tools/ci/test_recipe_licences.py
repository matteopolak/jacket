import hashlib
import json
import os
import shutil
import subprocess
import tempfile
import unittest
import urllib.error
from pathlib import Path
from unittest import mock

import recipe_licences as licences

MIT = "/* Copyright (c) 2019 Ann\n * Permission is hereby granted, free of charge. */\n"
ZLIB = "/* Copyright (C) 2020 Bob\n * Permission is granted to anyone to use this software. */\n"


class Compiled(unittest.TestCase):
    def tree(self, files: dict) -> Path:
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        root = Path(work.name)
        for name, text in files.items():
            (root / name).parent.mkdir(parents=True, exist_ok=True)
            (root / name).write_text(text, encoding="utf-8")
        return root

    def test_a_licence_in_an_included_file_must_be_shipped(self):
        tree = self.tree({
            "LICENSE": "Copyright (c) 2001 Zoe\n",
            "src/a.c": ZLIB + '#ifdef _WIN32\n#include "ext/b.h"\n#endif\n',
            "src/ext/b.h": MIT,
            "src/ext/unused.h": "// SPDX-License-Identifier: MIT\n// Copyright (c) 2019 Cy\n",
        })
        source = {"license": ["LICENSE"]}
        build = {"units": ["src/a.c"]}
        self.assertEqual(licences.uncovered(tree, source, build), {"src/ext/b.h": ["ann"]})
        self.assertEqual(licences.uncovered(tree, source | {"notices": ["src/ext/*.h"]}, build), {})

    def test_a_file_of_another_source_needs_that_source_s_licence(self):
        tree = self.tree({"LICENSE": "Copyright (c) 2001 Zoe\n", "src/a.c": '#include "b.h"\n'})
        other = self.tree({"LICENSE": "Copyright (c) 2019 Ann\n", "include/b.h": MIT})
        source, build = {"license": ["LICENSE"]}, {"units": ["src/a.c"], "include": ["@more/include"]}
        self.assertEqual(licences.uncovered(tree, source, build, {"more": (other, {})}), {"@more/include/b.h": ["ann"]})
        self.assertEqual(licences.uncovered(tree, source, build, {"more": (other, {"license": ["LICENSE"]})}), {})

    def test_a_file_included_by_a_source_beside_the_recipe_is_compiled(self):
        tree = self.tree({"LICENSE": "Copyright (c) 2001 Zoe\n", "lib.h": MIT})
        recipes = self.tree({"a.c": '#define IMPLEMENTATION\n#include "lib.h"\n'})
        build = {"sources": ["a.c"], "include": ["."]}
        with mock.patch.object(licences, "RECIPES", recipes):
            self.assertEqual(licences.uncovered(tree, {"license": ["LICENSE"]}, build), {"lib.h": ["ann"]})

    def test_a_file_included_by_a_unit_beside_the_recipe_is_compiled(self):
        tree = self.tree({"LICENSE": "Copyright (c) 2001 Zoe\n", "lib.h": MIT})
        recipes = self.tree({"a.cpp": '#include <lib.h>\n'})
        build = {"units": ["@recipe/a.cpp"], "include": ["."]}
        with mock.patch.object(licences, "RECIPES", recipes):
            self.assertEqual(licences.uncovered(tree, {"license": ["LICENSE"]}, build), {"lib.h": ["ann"]})

    def test_files_beside_the_recipe_are_read(self):
        beside = self.tree({"a.cpp": MIT, "config.h": ZLIB.replace("anyone", "anyone. " + MIT[3:-3])})
        tree = self.tree({"src/b.c": '#include "config.h"\n'})
        with mock.patch.object(licences, "RECIPES", beside):
            self.assertEqual(licences.uncovered(tree, {}, {"units": ["@recipe/a.cpp"]}), {"@recipe/a.cpp": ["ann"]})
            found = licences.uncovered(tree, {}, {"units": ["src/b.c"], "headers": ["config.h"]})
            self.assertEqual(list(found), ["@recipe/config.h"])

    def test_a_recipe_with_a_folder_has_its_files_there(self):
        recipes = self.tree({"config.h": "int beside;\n", "small/config.h": MIT})
        tree = self.tree({"src/b.c": '#include "config.h"\n'})
        with mock.patch.object(licences, "RECIPES", recipes):
            self.assertEqual(licences.own_folder("large"), recipes)
            build = {"units": ["src/b.c"], "headers": ["config.h"]}
            self.assertEqual(licences.uncovered(tree, {}, build, own=licences.own_folder("small")), {"@recipe/config.h": ["ann"]})

    def test_a_source_in_the_recipe_s_folder_is_read_there(self):
        recipes = self.tree({"a.c": "int beside;\n", "small/a.c": MIT})
        tree = self.tree({"src/b.c": "int b;\n"})
        with mock.patch.object(licences, "RECIPES", recipes):
            build = {"units": ["src/b.c"], "sources": ["a.c"]}
            self.assertEqual(licences.uncovered(tree, {}, build, own=licences.own_folder("small")), {"@recipe/a.c": ["ann"]})

    def test_a_choice_of_the_public_domain_asks_for_nothing(self):
        dual = MIT.replace("/* ", "/* Choose whichever you prefer: public domain, or\n * ")
        tree = self.tree({"src/a.c": dual})
        self.assertEqual(licences.uncovered(tree, {}, {"units": ["src/a.c"]}), {})

    def test_a_licence_given_by_name_beside_its_holder_must_be_shipped(self):
        tree = self.tree({
            "LICENSE": "Copyright (c) 2001 Zoe\n",
            "src/a.c": "// MIT License / Copyright (c) 2004, 2005 Ann\nint font;\n// Under the MIT license.\nint b;\n",
        })
        source = {"license": ["LICENSE"]}
        build = {"units": ["src/a.c"]}
        self.assertEqual(licences.uncovered(tree, source, build), {"src/a.c": ["ann"]})
        self.assertEqual(licences.uncovered(tree, source | {"notices": ["src/a.c"]}, build), {})

    def test_a_licence_named_with_its_file_is_that_file(self):
        header = '/* Copyright (c) 2018 Ann, Research\nUnder the MIT license. A copy is in the file\n"LICENSE". */\n'
        tree = self.tree({"LICENSE": "Copyright (c) 2018 Ann Corporation\n", "src/a.c": header})
        self.assertEqual(licences.uncovered(tree, {"license": ["LICENSE"]}, {"units": ["src/a.c"]}), {})

    def test_a_licence_file_at_an_address_is_not_shipped(self):
        font = "// Copyright (c) 2004 Ann\n// MIT license (see License.txt in http://example.com/fonts)\nint a;\n"
        tree = self.tree({"src/a.c": font})
        self.assertEqual(licences.uncovered(tree, {}, {"units": ["src/a.c"]}), {"src/a.c": ["ann"]})

    def test_a_notices_folder_the_source_lacks_is_an_error_that_names_it(self):
        with self.assertRaisesRegex(SystemExit, "gone/\\*.h, and the source has no folder gone"):
            licences.matching(self.tree({"a.c": MIT}), ["gone/*.h"])

    def test_a_cmake_build_compiles_everything_under_src(self):
        tree = self.tree({"src/video/x.h": MIT, "test/y.c": MIT.replace("Ann", "Dee")})
        self.assertEqual(licences.uncovered(tree, {}, {"cmake": {}}), {"src/video/x.h": ["ann"]})


class Overrides(unittest.TestCase):
    """The `[[when]]` tables of a recipe."""

    def test_a_version_in_range_replaces_the_values(self):
        table = {
            "source": {"tag": "v{version}", "url": "new"},
            "build": {"units": ["a.c"]},
            "when": [{"versions": ">=1.2, <1.9", "source": {"url": "old"}, "build": {"units": ["b.c"]}},
                     {"versions": "=1.8.3", "source": {"tag": "r{version}"}}],
        }
        old = {"source": {"tag": "v{version}", "url": "old"}, "build": {"units": ["b.c"]}}
        self.assertEqual(licences.of_version(table, "1.2"), table | old)
        self.assertEqual(licences.of_version(table, "1.8.3"),
                         table | old | {"source": {"tag": "r{version}", "url": "old"}})
        for version in ("1.1.9", "1.9.0", "1.10"):
            self.assertEqual(licences.of_version(table, version), table)

    def test_a_source_of_single_files_is_named_by_their_list(self):
        files = {"b/two.h": hashlib.sha256(b"2").hexdigest(), "a.h": hashlib.sha256(b"1").hexdigest()}
        listed = f"{files['a.h']}  a.h\n{files['b/two.h']}  b/two.h\n"
        entry = {"files": files}
        self.assertEqual(licences.source_hash(entry), hashlib.sha256(listed.encode()).hexdigest())
        with tempfile.TemporaryDirectory() as folder:
            served = Path(folder) / "served"
            served.mkdir()
            for name, text in (("a.h", "1"), ("two.h", "2")):
                (served / name).write_text(text, encoding="utf-8")

            def fetch(url: str, _digest: str, _name: str) -> Path:
                return served / url.rsplit("/", 1)[1]

            with (mock.patch.object(licences, "cache_dir", lambda: Path(folder)),
                  mock.patch.object(licences, "pinned", fetch)):
                tree = licences.unpacked("small", "1.0", "https://example.com/{file}", entry, "")
            self.assertEqual((tree / "b/two.h").read_text(encoding="utf-8"), "2")
            self.assertEqual(tree.name, licences.source_hash(entry))

    def test_a_change_inside_a_named_source_keeps_the_rest_of_it(self):
        table = {"sources": {"a": {"version": "2", "url": "u"}},
                 "when": [{"versions": "<2", "sources": {"a": {"version": "1"}}}]}
        self.assertEqual(licences.of_version(table, "1.0")["sources"], {"a": {"version": "1", "url": "u"}})


class Unread(unittest.TestCase):
    """A fill in which no compile of a recipe's source was seen."""

    def check(self, build: str, systems: str = "") -> dict:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / "recipes").mkdir()
            (root / "recipes/a.toml").write_text(
                f'{systems}default = "1"\n[source]\nlicense = ["LICENSE"]\n[versions]\n"1" = "{'f' * 64}"\n{build}', encoding="utf-8")
            tree = root / "sources/a/1" / ("f" * 24)
            tree.mkdir(parents=True)
            (tree / "LICENSE").write_text("Copyright (c) 2001 Zoe\n", encoding="utf-8")
            with mock.patch.object(licences, "RECIPES", root / "recipes"):
                return licences.unshipped_of_build({}, root / "sources")

    def test_a_library_of_the_system_has_nothing_to_compile(self):
        self.assertEqual(self.check(""), {})

    def test_a_library_its_project_publishes_is_not_compiled(self):
        self.assertEqual(self.check('[build.prebuilt]\nurl = "u"\n'), {})

    def test_a_library_that_does_not_build_here_is_not_compiled(self):
        other = "windows" if licences.recipe_tests.HOST != "windows" else "linux"
        self.assertEqual(self.check('[build]\nunits = ["a.c"]\n', f'systems = ["{other}"]\n'), {})

    def test_a_library_that_is_built_must_be_seen(self):
        with self.assertRaisesRegex(SystemExit, "no compile of its source was seen"):
            self.check('[build]\nunits = ["a.c"]\n')


class ClReports(unittest.TestCase):
    """`cl` names the list of what a unit read after the source file alone."""

    def test_two_recipes_with_a_source_of_one_name_keep_both_lists(self):
        with tempfile.TemporaryDirectory() as folder:
            work = Path(folder).resolve()
            for recipe in ("one", "two"):
                header = work / f"{recipe}.h"
                header.write_text(f"/* Copyright (c) 2020 {recipe} Ann\n Permission is hereby granted */\n",
                                  encoding="utf-8")
                option = licences.cl_reports(work / "listed", recipe)["CL"]
                written = Path(option.removeprefix('/sourceDependencies "').removesuffix('\\\\"'))
                (written / "same.c.json").write_text(
                    json.dumps({"Data": {"Source": str(header), "Includes": []}}), encoding="utf-8")
            read = licences.read_log(work / "none", work / "listed")
        self.assertEqual(sorted(who for names in read.values() for who in names), ["one ann", "two ann"])


@unittest.skipIf(os.name == "nt" or not shutil.which("cc"), "`cl` writes its own lists; needs `cc`")
class Wrapped(unittest.TestCase):
    def test_what_a_wrapped_compiler_reads_is_noted(self):
        with tempfile.TemporaryDirectory() as folder:
            work = Path(folder).resolve()
            (work / "log").mkdir()
            (work / "h.h").write_text("/* Copyright (c) 2020 Ann B.\n Permission is hereby granted */\n",
                                      encoding="utf-8")
            (work / "a.c").write_text('#include "h.h"\nint a;\n', encoding="utf-8")
            environment = dict(os.environ, **licences.wrappers(work / "bin", work / "log"))
            # With a dependency file of its own, as CMake asks for one, and without.
            for name, listing in (("a.o", ["-MD", "-MF", "a.d"]), ("b.o", [])):
                shutil.rmtree(work / "log")
                (work / "log").mkdir()
                subprocess.run([environment["CC"], *listing, "-c", "a.c", "-o", name], cwd=work,
                               env=environment, check=True)
                read = licences.read_log(work / "log", work / "none")

                self.assertTrue((work / name).is_file())
                self.assertEqual(read[(work / "h.h").as_posix()], {"ann b"}, listing)
            self.assertIn("h.h", (work / "a.d").read_text(encoding="utf-8"))


class Recipes(unittest.TestCase):
    """The default version of every recipe, which releases ship built. Its pinned source is downloaded once."""

    def test_every_compiled_licence_is_shipped(self):
        for recipe in licences.names():
            with self.subTest(recipe=recipe):
                self.assertEqual(licences.check(recipe), {})


class Download(unittest.TestCase):
    def test_an_address_that_fails_is_an_error_naming_the_version_and_the_address(self):
        table = {"source": {"url": "https://example.invalid/{version}.tar.gz", "root": "x"},
                 "versions": {"1.2.0": "0" * 64}}
        with tempfile.TemporaryDirectory() as cache, \
                mock.patch.object(licences, "cache_dir", return_value=Path(cache)), \
                mock.patch.object(licences, "pinned", side_effect=urllib.error.URLError("404")), \
                self.assertRaisesRegex(SystemExit, "lz4 1.2.0 from https://example.invalid/1.2.0.tar.gz"):
            licences.source_tree("lz4", table, "1.2.0")


if __name__ == "__main__":
    unittest.main()
