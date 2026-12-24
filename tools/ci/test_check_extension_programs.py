import os
import sys
import unittest

from check_extension_programs import ROOT, blocks, cargo_binary, check_block, problems

PAGE = "```jai\nmain :: () {}\n```\n\n```text\nhi\n```\n\n```jai no_run\nx\n```\n"


class Blocks(unittest.TestCase):
    def test_each_block_has_its_words_and_output(self):
        self.assertEqual([(words, out) for _, words, _, out in blocks(PAGE)], [("", "hi\n"), ("no_run", None)])

    def test_an_unknown_fence_word_is_an_error(self):
        self.assertIn("unknown fence", check_block(None, "p.md", 1, "ignore", "", None, False))

    def test_a_program_kept_out_of_the_browser_still_runs(self):
        self.assertIn("exit status", check_block("false", "p.md", 1, ",skip_on(wasm)", "", None, False))


@unittest.skipUnless(sys.platform == "linux", "the extension pages' programs are run on Linux")
class Pages(unittest.TestCase):
    def test_every_program_builds_and_prints_what_its_page_says(self):
        jaic = cargo_binary("jaic")
        self.assertTrue(jaic.is_file(), f"{jaic} is missing: cargo build -p jaic-cli")
        pages = sorted((ROOT / "docs/extensions").glob("*.md"))
        self.assertTrue(pages, "no page in docs/extensions")
        errors = problems(pages, jaic, gpu=bool(os.environ.get("JACKET_GPU")))
        self.assertEqual(errors, [], "\n".join(errors))


if __name__ == "__main__":
    unittest.main()
