import argparse
import unittest
from pathlib import Path, PureWindowsPath

import measure


class PathTests(unittest.TestCase):
    def test_every_path_is_absolute_since_the_compiler_runs_from_a_scratch_folder(self):
        arguments = argparse.Namespace(jaic="target/release/jaic", cache="cache", out="out", protoc_path=None,
                                       protobuf_src="protobuf/src")

        measure.absolute_paths(arguments)

        for name in ("jaic", "cache", "out", "protobuf_src"):
            self.assertEqual(Path(getattr(arguments, name)), Path.cwd() / getattr(arguments, name), name)
            self.assertTrue(Path(getattr(arguments, name)).is_absolute(), name)
        self.assertIsNone(arguments.protoc_path)

    def test_a_windows_path_is_written_with_forward_slashes_since_a_backslash_starts_an_escape(self):
        self.assertEqual(measure.jai_string(PureWindowsPath(r"D:\a\jacket\corpus")), '"D:/a/jacket/corpus"')


if __name__ == "__main__":
    unittest.main()
