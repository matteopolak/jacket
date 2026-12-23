import tempfile
import unittest
from pathlib import Path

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

    def test_a_choice_of_the_public_domain_asks_for_nothing(self):
        dual = MIT.replace("/* ", "/* Choose whichever you prefer: public domain, or\n * ")
        tree = self.tree({"src/a.c": dual})
        self.assertEqual(licences.uncovered(tree, {}, {"units": ["src/a.c"]}), {})

    def test_a_cmake_build_compiles_everything_under_src(self):
        tree = self.tree({"src/video/x.h": MIT, "test/y.c": MIT.replace("Ann", "Dee")})
        self.assertEqual(licences.uncovered(tree, {}, {"cmake": {}}), {"src/video/x.h": ["ann"]})


class Recipes(unittest.TestCase):
    """The default version of every recipe, which releases ship built. Its pinned source is downloaded once."""

    def test_every_compiled_licence_is_shipped(self):
        for recipe in licences.names():
            with self.subTest(recipe=recipe):
                self.assertEqual(licences.check(recipe), {})


if __name__ == "__main__":
    unittest.main()
