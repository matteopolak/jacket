"""The c-aggregate-abi generator writes the fixtures the native tests build, and writes them the same each time."""

import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from toolkit.repo import ROOT

GENERATOR = ROOT / "tests/compiler/native/c-aggregate-abi/generate.py"


def generate(out):
    subprocess.run([sys.executable, str(GENERATOR), "--out", out], check=True)
    return {p.relative_to(out): p.read_bytes() for p in Path(out).rglob("*") if p.is_file()}


class AggregateGenerator(unittest.TestCase):
    def test_output_has_both_fixtures_and_is_deterministic(self):
        with tempfile.TemporaryDirectory() as first, tempfile.TemporaryDirectory() as second:
            written = generate(first)
            self.assertIn(Path("c-aggregate-abi/shapes.c"), written)
            self.assertIn(Path("c-aggregate-abi/shapes_0.jai"), written)
            self.assertIn(Path("c-variadic-aggregates/variadics.c"), written)
            self.assertIn(Path("c-variadic-aggregates/variadics.jai"), written)
            self.assertEqual(written, generate(second))

    def test_the_output_folder_is_required(self):
        result = subprocess.run([sys.executable, str(GENERATOR)], capture_output=True, text=True, encoding="utf-8")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("--out", result.stderr)


if __name__ == "__main__":
    unittest.main()
