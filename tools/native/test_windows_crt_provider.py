"""Source contracts only; Windows execution is a separate required gate."""

import re
import unittest

from toolkit.repo import ROOT

SYMBOLS = {"_beginthreadex", "_endthreadex", "getenv", "_wgetenv"}


class WindowsCrtProvider(unittest.TestCase):
    def test_generated_private_library_mapping(self):
        source = (ROOT / "stdlib/Windows/declarations.jai").read_text()
        self.assertTrue('Crt :: #library,system "ucrt";' in source)
        self.assertLess(source.index("Crt ::"), source.index("#scope_export"))

    def test_crt_signatures_are_declared(self):
        # Large per-platform groups live in `declarations/`, loaded by declarations.jai; the C runtime procedures are in helpers.jai.
        files = [ROOT / "stdlib/Windows/declarations.jai", ROOT / "stdlib/Windows/helpers.jai", *sorted((ROOT / "stdlib/Windows/declarations").glob("*.jai"))]
        source = "".join(f.read_text() for f in files)
        signatures = re.findall(r"^\s*(\w+ ::[^;\n]+#foreign Crt);", source, re.M)
        self.assertEqual({line.split(" ::", 1)[0] for line in signatures}, SYMBOLS)


if __name__ == "__main__":
    unittest.main()
