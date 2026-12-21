"""The spec's groups and indexes (tools/spec/index.toml) agree with the pages of docs/spec: a page in no group, an entry that points
at a section that never mentions its term, or a keyword or directive a page uses that has no entry, fails here.
"""

import tempfile
import unittest
from pathlib import Path

import build
from toolkit.repo import ROOT
from toolkit.specdoc.citations import reference_problems
from toolkit.specdoc.spec import Spec


class RealSpecTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.spec = Spec.load(ROOT)

    def test_the_groups_the_index_and_the_pages_agree(self):
        self.assertEqual(self.spec.problems(), [])

    def test_the_contents_and_the_indexes_are_up_to_date(self):
        self.assertEqual(self.spec.stale(ROOT / "docs/spec"), [])

    def test_every_page_cites_its_sources_with_numbered_references(self):
        for page in self.spec.pages.values():
            self.assertEqual(reference_problems(page.references, page.path), [], page.path)

    def test_every_page_is_in_a_group(self):
        grouped = {stem for group in self.spec.groups for stem in group.pages}

        self.assertEqual(grouped, set(self.spec.pages))

    def test_the_indexes_are_not_empty(self):
        files = self.spec.render("site")

        for name in ("index-keywords.md", "index-directives.md", "index-operators.md", "index-symbols.md"):
            self.assertGreater(files[name].count("\n| ["), 5, name)

    def test_the_build_writes_the_contents_the_indexes_and_every_topic(self):
        files = self.spec.render("site")

        with tempfile.TemporaryDirectory() as tmp:
            build.write(files, Path(tmp))

            self.assertEqual(sorted(p.relative_to(tmp).as_posix() for p in Path(tmp).rglob("*.md")), sorted(files))
            self.assertEqual(len(files), len(self.spec.pages) + 5)


if __name__ == "__main__":
    unittest.main()
