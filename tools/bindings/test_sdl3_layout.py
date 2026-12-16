import doctest
import tempfile
import unittest
from pathlib import Path

from bindings import sdl3_layout

MERGED = """// Generated
#scope_export
#if OS == .WINDOWS {
    Wide :: struct {
        a: s32;
    }
} else {
    Wide :: struct {
        a: s64;
    }
}

#scope_file
#assert(size_of(Always) == 4);
#if OS == .MACOS || OS == .LINUX {
    #assert(size_of(Wide) == 8);
} else {
    #assert(size_of(Wide) == 4);
}
#assert(align_of(Always) == 4);
#assert(offset_of(Always, "_remove") == 12);
"""


class Layout(unittest.TestCase):
    def test_a_system_gets_the_branch_its_condition_names(self):
        for system, size in (("macos", 8), ("linux", 8), ("windows", 4)):
            header = sdl3_layout.layout_header(MERGED, system)
            self.assertIn(f"_Static_assert(sizeof(Wide) == {size},", header, system)
            self.assertEqual(header.count("sizeof(Wide)"), 1, system)

    def test_what_is_outside_every_block_is_for_every_system(self):
        for system in ("macos", "linux", "windows"):
            header = sdl3_layout.layout_header(MERGED, system)
            self.assertIn("sizeof(Always) == 4", header)
            self.assertIn("_Alignof(Always) == 4", header)

    def test_a_member_the_generator_renamed_is_checked_under_its_c_name(self):
        header = sdl3_layout.layout_header(MERGED, "linux")
        self.assertIn("offsetof(Always, remove) == 12", header)

    def test_the_committed_bindings_have_checks_for_every_system(self):
        text = sdl3_layout.DECLARATIONS.read_text(encoding="utf-8")
        for system in ("macos", "linux", "windows"):
            header = sdl3_layout.layout_header(text, system)
            self.assertGreater(header.count("_Static_assert"), 1000, system)
            self.assertIn("sizeof(SDL_Event) == 128", header)

    def test_the_header_is_written_into_a_folder_that_does_not_exist_yet(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "build" / "layout-macos-arm64.h"
            sdl3_layout.write_layout_header("macos", path)
            self.assertIn("_Static_assert", path.read_text(encoding="utf-8"))


def load_tests(loader, tests, pattern):
    tests.addTests(doctest.DocTestSuite(sdl3_layout))
    return tests


if __name__ == "__main__":
    unittest.main()
