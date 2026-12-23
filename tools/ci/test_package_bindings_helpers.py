import tempfile
import unittest
from pathlib import Path
from unittest import mock

import package_bindings_helpers as helpers


class Packaging(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)

    def test_static_archive_is_named_for_the_platform_and_drops_its_object(self):
        out = self.root / "out"
        out.mkdir()

        def fake(argv, check):
            if "-c" in argv:
                Path(argv[argv.index("-o") + 1]).write_text("", encoding="utf-8")
            else:
                Path(argv[-2]).write_text("archive", encoding="utf-8")

        # The tools are faked too: the archive's name is under test, not finding clang.
        with (
            mock.patch.object(helpers.subprocess, "run", side_effect=fake),
            mock.patch.object(helpers.build_generator_platform, "sdk_tool", lambda prefix, name, xcode: name),
        ):
            linux = helpers.build_static(self.root, "linux-x64", out)
            windows = helpers.build_static(self.root, "windows-x64", out)
        self.assertEqual(linux.name, "libgenerator_platform.a")
        self.assertEqual(windows.name, "generator_platform.lib")
        self.assertEqual(sorted(p.name for p in out.iterdir()), sorted([linux.name, windows.name]))


if __name__ == "__main__":
    unittest.main()
