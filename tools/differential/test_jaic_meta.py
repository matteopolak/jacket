import unittest
from pathlib import Path

from differential import jaic_meta as jm


class NormalizerTests(unittest.TestCase):
    def test_a_path_already_scrubbed_reads_the_same_as_the_path_it_replaced(self):
        dest = Path("/tmp/jaic_meta-x")
        normalize = jm.normalizer(dest, dest / "root", dest / "root")
        self.assertEqual(normalize("/tmp/jaic_meta-x/root/main.jai"), "main.jai")
        self.assertEqual(normalize("<scratch>/root/main.jai"), "main.jai")
        self.assertEqual(normalize("<scratch>/other/lib.jai"), "<scratch>/other/lib.jai")


if __name__ == "__main__":
    unittest.main()
