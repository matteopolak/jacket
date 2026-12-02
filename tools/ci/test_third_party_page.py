import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location(
    "page", Path(__file__).with_name("third_party_page.py")
)
page = importlib.util.module_from_spec(spec)
spec.loader.exec_module(page)


class PageTests(unittest.TestCase):
    def test_relative_links_become_absolute_and_others_stay(self):
        text = "[a](license.md) [b](../LICENSE#top) [c](https://x.y/z) [d](#here) [e](mailto:a@b.c)"
        out = page.absolute_links(text)
        self.assertIn("(" + page.BASE + "docs/license.md)", out)
        self.assertIn("(" + page.BASE + "LICENSE#top)", out)
        for kept in ("(https://x.y/z)", "(#here)", "(mailto:a@b.c)"):
            self.assertIn(kept, out)

    def test_the_real_page_has_no_relative_links_left(self):
        text = (page.ROOT / "docs/third-party.md").read_text(encoding="utf-8")
        self.assertIsNone(page.LINK.search(page.absolute_links(text)))


if __name__ == "__main__":
    unittest.main()
