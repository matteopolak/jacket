"""The spec's groups and indexes (tools/spec/index.toml) agree with the pages of docs/spec: a page in no group, an entry that points
at a section that never mentions its term, or a keyword or directive a page uses that has no entry, fails here.
"""

import json
import re
import tempfile
import unittest
from pathlib import Path

import build
from toolkit.repo import ROOT
from toolkit.specdoc.citations import reference_problems
from toolkit.specdoc.spec import Spec, mentions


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

    def test_the_keywords_and_directives_are_the_compilers(self):
        lexicon = json.loads((ROOT / "editors/lexicon.json").read_text(encoding="utf-8"))
        words = {word for group in lexicon["words"].values() for word in group}
        directives = {f"#{name}" for group in lexicon["directives"].values() for name in group}

        self.assertEqual(set(self.spec.keywords) - words, set())
        self.assertEqual(set(self.spec.directives) - directives, set())

    def test_a_summary_names_its_term(self):
        for table in (self.spec.keywords, self.spec.directives, self.spec.symbols, *self.spec.operators.values()):
            for term, target in self.spec.entries(table).items():
                summary = target.summary(term)
                self.assertTrue(not summary or summary.endswith("...") or mentions([summary], term, ""), f"{term}: {summary}")

    def test_every_row_of_an_index_has_three_cells(self):
        for name, page in self.spec.generated().items():
            for line in page.splitlines():
                if line.startswith("|"):
                    self.assertEqual(len(re.split(r"(?<!\\)\|", line)), 5, f"{name}: {line}")

    def test_the_build_writes_the_contents_the_indexes_and_every_topic(self):
        files = self.spec.render("site")

        with tempfile.TemporaryDirectory() as tmp:
            build.write(files, Path(tmp))

            self.assertEqual(sorted(p.relative_to(tmp).as_posix() for p in Path(tmp).rglob("*.md")), sorted(files))
            self.assertEqual(len(files), len(self.spec.pages) + 5)


if __name__ == "__main__":
    unittest.main()
