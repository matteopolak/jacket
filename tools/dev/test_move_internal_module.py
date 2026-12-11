import subprocess
import tempfile
import unittest
from pathlib import Path

import move_internal_module as mover

INTERNAL = """// Finds a value.
find :: (x: int) -> int {
    return helper(x);
}

#scope_file
helper :: (x: int) -> int { return x; }
"""


class MoveTests(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.root = Path(self.dir.name)
        stdlib = self.root / "stdlib"
        (stdlib / "internal" / "scan").mkdir(parents=True)
        (stdlib / "Basic").mkdir()
        (stdlib / "internal" / "scan" / "module.jai").write_text(INTERNAL)
        (stdlib / "Basic" / "module.jai").write_text('#load "arrays.jai";\n')
        (stdlib / "Basic" / "arrays.jai").write_text(
            'Scan :: #import "internal/scan";\nuse :: () { Scan.find(1); }\n'
        )
        subprocess.run(["git", "init", "-q"], cwd=self.root, check=True)
        subprocess.run(["git", "add", "-A"], cwd=self.root, check=True)
        self.saved = (mover.ROOT, mover.STDLIB)
        mover.ROOT, mover.STDLIB = self.root, stdlib

    def tearDown(self):
        mover.ROOT, mover.STDLIB = self.saved
        self.dir.cleanup()

    def test_the_module_moves_into_its_user_and_the_alias_goes(self):
        mover.move("scan", "Basic", "scan_", True)
        basic = self.root / "stdlib" / "Basic"

        self.assertFalse((self.root / "stdlib" / "internal" / "scan").exists())
        self.assertEqual(
            (basic / "module.jai").read_text(),
            '#load "arrays.jai";\n#load "scan.jai";\n',
        )
        self.assertEqual(
            (basic / "arrays.jai").read_text(), "use :: () { scan_find(1); }\n"
        )
        moved = (basic / "scan.jai").read_text()
        self.assertTrue(moved.startswith("#scope_module\n"))
        self.assertIn("scan_find :: (x: int)", moved)
        self.assertIn("\n#scope_file\nhelper ::", moved)

    def test_a_dry_run_changes_nothing(self):
        mover.move("scan", "Basic", "scan_", False)

        self.assertTrue(
            (self.root / "stdlib" / "internal" / "scan" / "module.jai").exists()
        )
        self.assertFalse((self.root / "stdlib" / "Basic" / "scan.jai").exists())

    def test_a_test_that_imports_the_module_stops_the_move(self):
        tests = self.root / "stdlib" / "Basic" / "tests"
        tests.mkdir()
        (tests / "t.jai").write_text('S :: #import "../../internal/scan";\n')

        with self.assertRaises(SystemExit):
            mover.move("scan", "Basic", "scan_", True)

    def test_a_name_the_user_already_declares_stops_the_move(self):
        (self.root / "stdlib" / "Basic" / "arrays.jai").write_text(
            'helper :: () {}\nS :: #import "internal/scan";\n'
        )

        with self.assertRaises(SystemExit):
            mover.move("scan", "Basic", "", True)


if __name__ == "__main__":
    unittest.main()
