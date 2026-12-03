import unittest

import coverage_summary
from toolkit.repo import ROOT


def entry(path, covered, count):
    summary = {key: {"covered": covered, "count": count} for key in ("lines", "functions", "regions")}
    return {"filename": str(ROOT / path), "summary": summary}


class Summary(unittest.TestCase):
    def test_counts_only_repository_crates_and_lists_the_least_covered(self):
        export = {"data": [{"files": [
            entry("crates/jaic/src/lexer.rs", 90, 100),
            entry("crates/jaic/src/parser.rs", 10, 100),
            entry("crates/jacket/src/lib.rs", 0, 50),
            entry("fuzz/harness/src/lib.rs", 5, 10),
            {"filename": "/rustc/abc/library/core/src/fmt.rs", "summary": entry("x", 1, 1000)["summary"]},
        ]}]}
        text = coverage_summary.markdown("lexer", export)

        self.assertIn("### Fuzz coverage: `lexer`", text)
        # 105 of 260 lines; the standard library is left out.
        self.assertIn("| 40.4% of 260 |", text)
        self.assertIn("| `crates/jaic` | 50.0% | 200 |", text)
        # A crate the target never reaches is not a row, and its files are not "least covered".
        self.assertNotIn("crates/jacket", text)
        least = text.split("Least-covered")[1]
        self.assertLess(least.index("parser.rs"), least.index("lexer.rs"))
        # Files under MIN_LINES lines are left out of that list.
        self.assertNotIn("harness/src/lib.rs", least)

    def test_paths_outside_the_repository_have_no_crate(self):
        self.assertIsNone(coverage_summary.crate_of("/rustc/abc/library/std/src/io.rs"))
        self.assertEqual(coverage_summary.crate_of(str(ROOT / "crates/jaic/src/a.rs")), "crates/jaic")


if __name__ == "__main__":
    unittest.main()
