#!/usr/bin/env python3
"""Notices kept in source comments reach `licenses/<source>/`, as `jacket`'s own builds ship them."""

import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from native_libs import build_native_libs, source_notices


def tree(files):
    scratch = tempfile.TemporaryDirectory()
    for name, text in files.items():
        path = Path(scratch.name) / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
    return scratch, Path(scratch.name)


class Gather(unittest.TestCase):
    # The cases of crates/jacket/src/recipe/tests.rs, so that the two readers agree.
    def test_each_notice_once_under_the_files_that_hold_it(self):
        scratch, top = tree({
            "m/a.c": "/* Copyright (C) Sun */\n/* adds */\nint a;\n",
            "m/b.c": "/* Copyright (C) Sun */\nint b;\n",
            "p/x.xml": "<protocol><copyright>\n  Copyright Ann\n</copyright></protocol>",
            "m/skipped.h": "/* Copyright Bob */",
        })
        with scratch:
            self.assertEqual(
                source_notices.gather(top, ["m/*.c", "p/x.xml"]),
                "m/a.c, m/b.c\n\n/* Copyright (C) Sun */\n\np/x.xml\n\nCopyright Ann\n",
            )

    def test_line_comments_are_one_notice_and_strings_are_not_comments(self):
        scratch, top = tree({"a.h": (
            'const char *s = "/* Copyright (c) 1 */";\n// to avoid copyright issues\nint a; /* recognize copyright laws */\n'
            "// Licensed under MIT:\n// Copyright (c) 2019 Ann\n//   Permission is granted.\n\n// unrelated\n"
        )})
        with scratch:
            self.assertEqual(
                source_notices.gather(top, ["a.h"]),
                "a.h\n\n// Licensed under MIT:\n// Copyright (c) 2019 Ann\n//   Permission is granted.\n",
            )


class Shipped(unittest.TestCase):
    def test_a_library_build_writes_the_notices_its_recipe_lists(self):
        scratch, top = tree({"LICENSE.txt": "MIT\n", "imgui_draw.cpp": "// Copyright (c) 2004 Tristan Grimmer\n"})
        with scratch:
            build_native_libs.copy_licenses("imgui", {"license": ["LICENSE.txt"]}, top, top / "out")
            written = (top / "out/licenses/imgui" / source_notices.FILE).read_text(encoding="utf-8")
            self.assertIn("Copyright (c) 2004 Tristan Grimmer", written)

    def test_a_source_pinned_as_single_files_needs_only_their_notices(self):
        sources = build_native_libs.load_manifest()["sources"]
        for name, source in sources.items():
            with self.subTest(name):
                entries = source_notices.entries(name, source)
                if "archive" not in source:
                    self.assertLessEqual(set(entries), set(source.get("files", {})))
        self.assertEqual(source_notices.entries("pl_mpeg", sources["pl_mpeg"]), ["pl_mpeg.h"])

    def test_official_binaries_ship_the_notices_of_the_source_they_were_built_from(self):
        manifest = build_native_libs.load_manifest()
        sources = manifest["sources"]
        for name, lib in manifest["libraries"].items():
            for plat, binaries in lib.get("prebuilt", {}).items():
                with self.subTest(name, platform=plat):
                    archive = sources[binaries["source"]]
                    self.assertEqual(source_notices.entries(binaries["source"], archive), [])
                    source = archive["built-from"]
                    files = build_native_libs.shipped_files({"libraries": {name: lib}, "sources": sources}, plat)
                    self.assertIn(f"licenses/{source}/{source_notices.FILE}", files)
                    self.assertIn(archive["revision"].rsplit("-", 1)[0], sources[source]["revision"])

    def test_the_notices_are_part_of_what_a_library_ships(self):
        manifest = build_native_libs.load_manifest()
        for source in ("freetype", "harfbuzz", "imgui", "mojoshader"):
            with self.subTest(source):
                libraries = {name: lib for name, lib in manifest["libraries"].items() if lib.get("source") == source}
                files = build_native_libs.shipped_files({"libraries": libraries, "sources": manifest["sources"]}, "linux-x64")
                self.assertIn(f"licenses/{source}/{source_notices.FILE}", files)


if __name__ == "__main__":
    unittest.main()
