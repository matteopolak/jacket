"""Source contracts only; Windows execution is a separate required gate."""

import re
import unittest

from toolkit.repo import ROOT

SYMBOLS = {"_beginthreadex", "_endthreadex", "getenv", "_wgetenv"}
DECLARATIONS = sorted((ROOT / "stdlib/Windows/declarations").glob("windows-*.jai"))


class WindowsCrtProvider(unittest.TestCase):
    def test_a_file_is_generated_for_each_cpu(self):
        self.assertEqual([f.name for f in DECLARATIONS], ["windows-arm64.jai", "windows-x64.jai"])

    def test_generated_private_library_mapping(self):
        for declarations in DECLARATIONS:
            source = declarations.read_text()
            self.assertTrue('Crt :: #library,system "ucrt";' in source, declarations.name)
            self.assertLess(source.index("Crt ::"), source.index("#scope_export"), declarations.name)

    def test_crt_signatures_are_declared(self):
        # The generated declarations are one file per CPU in `declarations/`, loaded by declarations.jai; the C runtime procedures are in helpers.jai.
        helpers = (ROOT / "stdlib/Windows/helpers.jai").read_text()
        for declarations in DECLARATIONS:
            source = declarations.read_text() + helpers
            signatures = re.findall(r"^\s*(\w+ ::[^;\n]+#foreign Crt);", source, re.M)
            self.assertEqual({line.split(" ::", 1)[0] for line in signatures}, SYMBOLS, declarations.name)


if __name__ == "__main__":
    unittest.main()
