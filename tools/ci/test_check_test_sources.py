import sys
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

sys.path.insert(0, str(Path(__file__).parent))
import check_test_sources as c

KEYS = {"tsoding/markut", "jblow-2015-05-08-replacing-printf-part-3"}


def run(files: dict[str, str], baseline=()):
    with TemporaryDirectory() as tmp:
        for rel, text in files.items():
            path = Path(tmp) / rel
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8")
        return c.problems(sorted(files), list(baseline), KEYS, Path(tmp))


class CheckTestSources(unittest.TestCase):
    def test_a_cited_or_own_test_passes(self):
        files = {"tests/compiler/regressions/a.jai": "// Cites: [@tsoding/markut, src/main.jai:40]\n",
                 "tests/compiler/regressions/b.jai": "// Ours: a diagnostic\n"}
        self.assertEqual(run(files), [])

    def test_a_test_without_a_line_must_be_listed(self):
        files = {"tests/compiler/regressions/a.jai": "main :: () {}\n"}
        self.assertEqual(len(run(files)), 1)
        self.assertEqual(run(files, ["tests/compiler/regressions/a.jai"]), [])

    def test_a_listed_test_with_a_line_is_stale(self):
        files = {"tests/compiler/regressions/a.jai": "// Ours: x\n"}
        self.assertEqual(len(run(files, ["tests/compiler/regressions/a.jai"])), 1)

    def test_unknown_keys_and_bad_locations_fail(self):
        files = {"tests/compiler/regressions/a.jai": "// Cites: [@nobody/nothing, a.jai:1]\n",
                 "tests/compiler/regressions/b.jai": "// Cites: [@jblow-2015-05-08-replacing-printf-part-3, soon]\n"}
        self.assertEqual(len(run(files)), 2)

    def test_helpers_are_out_of_scope(self):
        files = {"tests/compiler/regressions/modules/M/module.jai": "x :: 1;\n"}
        self.assertEqual(run(files), [])


if __name__ == "__main__":
    unittest.main()
