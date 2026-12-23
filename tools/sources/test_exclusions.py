import tempfile
import unittest
from pathlib import Path

from sources import exclusions, merge
from sources.citations import Cite

DECLARATIONS = {("Math", "sqrt")}


def info(url):
    return (False, "2026-01-01")


class ExclusionTests(unittest.TestCase):
    def setUp(self):
        self.excluded = exclusions.Exclusions(
            {"ctzcs": "used jacket"}, extra={"https://github.com/o/with-toml"}
        )

    def test_an_owner_on_the_list_excludes_every_repository_of_theirs(self):
        self.assertIn("https://github.com/CtzCS/JaiLib", self.excluded)
        self.assertIn("https://github.com/ctzcs/other.git", self.excluded)
        self.assertNotIn("https://github.com/someone/JaiLib", self.excluded)

    def test_a_listed_repository_is_excluded_without_its_owner(self):
        listed = exclusions.Exclusions({"o/r": "holds a jacket.toml"})
        self.assertIn("https://github.com/O/R", listed)
        self.assertNotIn("https://github.com/o/other", listed)

    def test_a_citation_of_an_excluded_repository_is_reported(self):
        cites = [
            Cite("Math.sqrt", "ctzcs/jailib", "a.jai:2", "code", ""),
            Cite("Math.sqrt", "o/with-toml", "a.jai:2", "code", ""),
            Cite("Math.sqrt", "someone/ok", "a.jai:2", "code", ""),
            Cite("Math.sqrt", "jblow-2015-05-08-talk", "1:00", "spoken", ""),
        ]
        problems = exclusions.citation_problems(cites, self.excluded)
        self.assertEqual(2, len(problems))
        self.assertIn("ctzcs/jailib", problems[0])
        self.assertIn("o/with-toml", problems[1])

    def test_refresh_keeps_repository_lines_after_the_logins(self):
        text = exclusions.render(["b", "A"], {}, {"o/r": "holds a jacket.toml"})
        self.assertEqual(["A", "b", "o/r"], [line.split("\t")[0] for line in text.splitlines()])

    def test_an_excluded_repository_yields_no_citations(self):
        compiler = [
            {
                "url": "https://github.com/ctzcs/JaiLib",
                "commit": "c",
                "file": "a.jai",
                "line": 2,
                "module": "Math",
                "name": "sqrt",
                "kind": "procedure",
            }
        ]
        tokens = [
            {
                "module": "Math",
                "name": "sqrt",
                "citations": [
                    {
                        "repo": "https://github.com/o/with-toml",
                        "commit": "c",
                        "path": "b.jai",
                        "line": 4,
                    }
                ],
            }
        ]
        self.assertEqual(
            merge.merge(DECLARATIONS, compiler, tokens, info, self.excluded), {}
        )
        kept = dict(tokens[0]["citations"][0], repo="https://github.com/free/lib")
        chosen = merge.merge(
            DECLARATIONS,
            compiler,
            [{"module": "Math", "name": "sqrt", "citations": [kept]}],
            info,
            self.excluded,
        )
        self.assertEqual(
            [c.url for c in chosen[("Math", "sqrt")]], ["https://github.com/free/lib"]
        )

    def test_a_repository_that_uses_jacket_is_found_with_the_reason(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            files = {
                "A--Toml/jacket.toml": b"",
                "a--readme/docs/README.md": b"Build it with `jaic main.jai`.\n",
                "a--script/build": b"#!/bin/sh\njaic build.jai\n",
                "a--other/main.jai": b"jaico := 1; my_jaic := 2; // jai main.jai\n",
                "a--binary/tool": b"\0 jaic \0",
            }
            for name, data in files.items():
                (root / name).parent.mkdir(parents=True)
                (root / name).write_bytes(data)
            self.assertEqual(
                exclusions.using_jacket(root, allowed=set()),
                {"a/toml": "holds a jacket.toml", "a/readme": "names jaic", "a/script": "names jaic"},
            )

    def test_an_allowed_repository_is_not_listed_for_naming_jaic(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            for name in ("A--Word/main.jai", "a--toml/jacket.toml", "a--toml/main.jai"):
                (root / name).parent.mkdir(parents=True, exist_ok=True)
                (root / name).write_bytes(b"jaic\n")
            self.assertEqual(
                exclusions.using_jacket(root, allowed={"a/word", "a/toml"}),
                {"a/toml": "holds a jacket.toml"},
            )

    def test_no_allowed_repository_is_on_the_excluded_list(self):
        allowed = exclusions.load_allowed()
        self.assertIn("onelivesleft/jai-cookbook", allowed)
        self.assertFalse(allowed & set(exclusions.load_owners()))

    def test_the_list_in_the_repository_loads(self):
        self.assertIn("max3a3", exclusions.load_owners())


if __name__ == "__main__":
    unittest.main()
