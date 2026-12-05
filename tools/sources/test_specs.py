import unittest

from sources import citations as cs
from sources import keys, media, specs


HEADER = """
/* MH_COMMENTED is only named in a comment */
#define MH_MAGIC 0xfeedface // MH_TRAILING
struct load_command { uint32_t cmd; };
"""
CONFIG = {
    "spec-test-loader-h": {"title": "loader.h", "publisher": "Test", "url": "https://example.test/loader.h",
                           "root": "sdk", "file": "loader.h", "modules": ["executable_formats"]},
}


class SpecTests(unittest.TestCase):
    def test_identifiers_skip_comments(self):
        found = specs.identifiers(HEADER)
        self.assertIn("MH_MAGIC", found)
        self.assertIn("load_command", found)
        self.assertNotIn("MH_COMMENTED", found)
        self.assertNotIn("MH_TRAILING", found)

    def test_a_declaration_the_header_names_is_cited_by_that_name(self):
        rows = [{"module": "executable_formats", "symbol": "MH_MAGIC"},
                {"module": "executable_formats", "symbol": "parse_mach_o"},
                {"module": "Basic", "symbol": "load_command"}]
        found = specs.citations(CONFIG, rows, lambda entry: HEADER)
        self.assertEqual(found, [cs.Cite("executable_formats.MH_MAGIC", "spec-test-loader-h", "MH_MAGIC", "spec", "")])

    def test_a_document_without_a_file_gives_no_rows_but_has_a_heading(self):
        config = {**CONFIG, "spec-test-format": {"title": "Format", "publisher": "Test", "url": "https://example.test/f"}}
        rows = [{"module": "executable_formats", "symbol": "MH_MAGIC"}]
        self.assertEqual(len(specs.citations(config, rows, lambda entry: HEADER)), 1)
        self.assertIn("## spec-test-format", specs.render_md(config))

    def test_spec_keys_and_locators(self):
        self.assertEqual(keys.kind_of("spec-macos-sdk-mach-o-loader-h"), "spec")
        self.assertIsNone(media.locator_problem("spec-macos-sdk-mach-o-loader-h", "MH_MAGIC"))
        self.assertIsNotNone(media.locator_problem("spec-macos-sdk-mach-o-loader-h", "two words"))

    def test_the_catalogue_has_a_heading_per_spec(self):
        self.assertIn("## spec-test-loader-h", specs.render_md(CONFIG))


if __name__ == "__main__":
    unittest.main()
