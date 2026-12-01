import tempfile
import unittest
from pathlib import Path

from bench.doc_results import replace_block, update_docs

PAGE = """# Json

Intro.

<!-- bench-results:json -->
Not run yet.
<!-- /bench-results:json -->

## Rest

Text after.
"""


class ReplaceBlockTests(unittest.TestCase):
    def test_replaces_only_between_the_markers(self):
        updated = replace_block(PAGE, 'json', '| a | b |\n| --- | --- |\n\nCaption.')
        self.assertEqual(updated, PAGE.replace('Not run yet.', '| a | b |\n| --- | --- |\n\nCaption.'))

    def test_is_idempotent(self):
        once = replace_block(PAGE, 'json', '| a |\n\nCaption.')
        self.assertEqual(replace_block(once, 'json', '| a |\n\nCaption.'), once)

    def test_leaves_other_comparisons_alone(self):
        text = PAGE + '<!-- bench-results:csv -->\nold\n<!-- /bench-results:csv -->\n'
        self.assertIn('\nold\n', replace_block(text, 'json', 'new'))

    def test_missing_marker_fails(self):
        with self.assertRaisesRegex(ValueError, 'no `<!-- bench-results:csv -->`'):
            replace_block(PAGE, 'csv', 'new')
        with self.assertRaisesRegex(ValueError, 'no `<!-- /bench-results:json -->`'):
            replace_block(PAGE.replace('<!-- /bench-results:json -->\n', ''), 'json', 'new')

    def test_unbalanced_markers_fail(self):
        doubled = PAGE.replace('Not run yet.', '<!-- bench-results:json -->')
        with self.assertRaisesRegex(ValueError, 'each appear once'):
            replace_block(doubled, 'json', 'new')
        swapped = '<!-- /bench-results:json -->\nx\n<!-- bench-results:json -->\n'
        with self.assertRaisesRegex(ValueError, 'comes before'):
            replace_block(swapped, 'json', 'new')


class UpdateDocsTests(unittest.TestCase):
    def test_writes_the_page_that_holds_the_marker(self):
        with tempfile.TemporaryDirectory(dir=Path(__file__).resolve().parent) as folder:
            pages = Path(folder)
            (pages / 'json.md').write_text(PAGE, encoding='utf-8')
            (pages / 'other.md').write_text('# Other\n', encoding='utf-8')
            update_docs('json', '| t |', 'Caption.', pages)
            self.assertEqual((pages / 'json.md').read_text(encoding='utf-8'), PAGE.replace('Not run yet.', '| t |\n\nCaption.'))
            self.assertEqual((pages / 'other.md').read_text(encoding='utf-8'), '# Other\n')

    def test_a_page_without_the_marker_fails(self):
        with tempfile.TemporaryDirectory(dir=Path(__file__).resolve().parent) as folder:
            (Path(folder) / 'json.md').write_text(PAGE, encoding='utf-8')
            with self.assertRaisesRegex(SystemExit, 'bench-results:csv'):
                update_docs('csv', '| t |', 'Caption.', Path(folder))


if __name__ == '__main__':
    unittest.main()
