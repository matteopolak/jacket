#!/usr/bin/env python3
"""The Debug helper counts as current only when it was built from the sources that are there."""

from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(
    1,
    str(
        next(
            p / "tools"
            for p in Path(__file__).resolve().parents
            if (p / "tools" / "toolkit").is_dir()
        )
    ),
)
from developer_checks import build_developer_debug as helper


class Stale(unittest.TestCase):
    def test_goes_by_contents(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            source, script = directory / "runtime.c", directory / "build.py"
            source.write_text("int one;\n", encoding="utf-8")
            script.write_text("flags\n", encoding="utf-8")

            def stale():
                return helper.stale(directory, script, "Linux")

            self.assertIn("is not there", stale())
            (directory / helper.LIBRARIES["Linux"]).write_bytes(b"")
            self.assertIn("other sources", stale())
            (directory / helper.STAMP.name).write_text(
                helper.source_hash(directory, script) + "\n", encoding="utf-8"
            )
            self.assertIsNone(stale())
            # Written again with the same contents: newer, and still current.
            source.write_text("int one;\n", encoding="utf-8")
            self.assertIsNone(stale())
            source.write_text("int two;\n", encoding="utf-8")
            self.assertIn("other sources", stale())


if __name__ == "__main__":
    unittest.main()
