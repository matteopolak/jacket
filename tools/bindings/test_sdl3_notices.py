import tempfile
import unittest
from pathlib import Path

from bindings import sdl3_notices


class Notices(unittest.TestCase):
    def test_native_notice_paths_and_order_are_host_independent(self):
        with tempfile.TemporaryDirectory() as folder:
            directory = Path(folder) / "src/nested"
            directory.mkdir(parents=True)
            (directory / "Z.c").write_bytes(b"/* Copyright upper fixture */\n")
            (directory / "a.c").write_bytes(b"/* Copyright lower fixture */\n")
            notices = sdl3_notices.native_notices(Path(folder))
        self.assertIn("src/nested/Z.c\n/* Copyright upper fixture */", notices)
        self.assertIn("src/nested/a.c\n/* Copyright lower fixture */", notices)
        self.assertLess(notices.index("src/nested/Z.c"), notices.index("src/nested/a.c"))

    def test_a_file_with_the_same_notice_as_another_is_listed_with_it(self):
        with tempfile.TemporaryDirectory() as folder:
            directory = Path(folder) / "src"
            directory.mkdir()
            (directory / "a.c").write_bytes(b"/* Copyright shared */\n")
            (directory / "b.h").write_bytes(b"/* Copyright shared */\n")
            notices = sdl3_notices.native_notices(Path(folder))
        self.assertEqual(notices.count("Copyright shared"), 1)
        self.assertIn("src/a.c, src/b.h\n/* Copyright shared */", notices)

    def test_header_notices_name_each_header_that_opens_with_a_comment(self):
        with tempfile.TemporaryDirectory() as folder:
            directory = Path(folder) / "include/SDL3"
            directory.mkdir(parents=True)
            (directory / "SDL_a.h").write_text("/* A licence */\nint a;\n", encoding="utf-8")
            (directory / "SDL_b.h").write_text("int b;\n", encoding="utf-8")
            notices = sdl3_notices.header_notices(Path(folder))
        self.assertIn("SDL_a.h\n/* A licence */", notices)
        self.assertNotIn("SDL_b.h", notices)


if __name__ == "__main__":
    unittest.main()
