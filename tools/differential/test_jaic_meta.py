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

    def test_a_scrubbed_path_with_windows_separators_maps_to_the_original_file(self):
        dest = Path("/tmp/jaic_meta-x")
        normalize = jm.normalizer(dest, dest / "root", dest / "root")
        self.assertEqual(normalize("<scratch>\\root\\main.jai"), "main.jai")

    def test_a_scrubbed_position_inside_a_message_maps_to_the_original_line(self):
        dest = Path("/tmp/jaic_meta-x")
        normalize = jm.normalizer(dest, dest / "root", dest / "root")
        origin = {"main.jai": (("main.jai", 1), ("main.jai", 1), ("main.jai", 2))}
        program = jm.meta.Program(dest, "main.jai", origin=origin)
        for path in ("<scratch>/root/main.jai", "<scratch>\\root\\main.jai"):
            self.assertEqual(jm.meta.map_text(program, f"called at {path}:3:5", normalize), "called at main.jai:2:5")


if __name__ == "__main__":
    unittest.main()
