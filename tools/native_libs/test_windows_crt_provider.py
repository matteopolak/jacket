"""Source contracts only; Windows execution is a separate required gate."""

import re
import unittest

from toolkit.repo import ROOT

SYMBOLS = {"_beginthreadex", "_endthreadex", "getenv", "_wgetenv"}
DECLARATIONS = sorted((ROOT / "stdlib/internal/bindings/windows-api").glob("*/declarations/windows*.jai"))


class WindowsCrtProvider(unittest.TestCase):
    def test_one_file_of_each_part_holds_every_cpu(self):
        self.assertEqual({f.name for f in DECLARATIONS}, {"windows.jai"})
        # The CPUs differ in a few declarations, each an `#if CPU == .X64 { ... } else { ... }` block.
        self.assertIn("#if CPU == .X64 {", (ROOT / "stdlib/internal/bindings/windows-api/types/declarations/windows.jai").read_text(encoding="utf-8"))

    def test_generated_private_library_mapping(self):
        # A part keeps the libraries its own declarations use, so the C runtime's is only where something names it.
        for declarations in DECLARATIONS:
            source = declarations.read_text(encoding="utf-8")
            if "Crt ::" in source:
                self.assertLess(source.index("Crt ::"), source.index("#scope_export"), str(declarations))

    def test_crt_signatures_are_declared(self):
        # The generated declarations are one file in each part's `declarations/` with a block for each CPU difference; the C runtime procedures are in helpers.jai.
        helpers = (ROOT / "stdlib/Windows/helpers.jai").read_text(encoding="utf-8")
        source = "".join(declarations.read_text(encoding="utf-8") for declarations in DECLARATIONS) + helpers
        signatures = re.findall(r"^\s*(\w+ ::[^;\n]+#foreign Crt);", source, re.M)
        self.assertEqual({line.split(" ::", 1)[0] for line in signatures}, SYMBOLS)


if __name__ == "__main__":
    unittest.main()
