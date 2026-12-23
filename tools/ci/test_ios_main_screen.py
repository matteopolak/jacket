"""tools/ci/ios_main_screen.py: which screen of a simulator the smoke check captures."""
import subprocess
import sys
import unittest
from pathlib import Path

import ios_main_screen

# What `simctl io UDID enumerate` of Xcode 16.4 lists for an iPhone, without the ports that are no screens.
XCODE_16 = """Port:
    Class: Display
    Display class: 0
    Default width: 1206

Port:
    Class: DisplayAdapter
    Creatable Screen Properties:
    (101) CarPlay:
        Screen ID: 101
        Name: CarPlay
        Screen Type: CarPlay
    Connected Screens:
    (1) LCD:
        Screen ID: 1
        Name: LCD
        Seed: 6
        Screen Type: Integrated
"""

# The same of Xcode 26.6, which also lists the television output.
XCODE_26 = XCODE_16 + """    (2) TVOut:
        Screen ID: 2
        Name: TVOut
        Unique ID: PurpleTVOut
        Screen Type: TVOut

Port:
    Class: Accelerator
"""


def integrated(*names: str) -> str:
    screens = "".join(f"    ({i}) {name}:\n        Screen ID: {i}\n        Name: {name}\n        Screen Type: Integrated\n"
                      for i, name in enumerate(names, 1))
    return f"Port:\n    Connected Screens:\n{screens}"


class MainScreen(unittest.TestCase):
    @staticmethod
    def run_on(text: str) -> subprocess.CompletedProcess:
        return subprocess.run([sys.executable, str(Path(ios_main_screen.__file__))], input=text, capture_output=True,
                              text=True, encoding="utf-8", check=False)

    def test_the_only_built_in_screen_is_the_internal_one(self):
        for text in (XCODE_16, XCODE_26):
            self.assertEqual(self.run_on(text).stdout, "internal\n")

    def test_a_folding_phone_has_a_primary_screen(self):
        # Written from the names a folding iPhone has, not copied from a simulator's output.
        self.assertEqual(self.run_on(integrated("secondary", "primary")).stdout, "primary\n")

    def test_an_unknown_set_of_screens_is_an_error_that_lists_them(self):
        done = self.run_on(integrated("left", "right"))
        self.assertEqual((done.returncode, done.stdout), (1, ""))
        self.assertIn("Name: left", done.stderr)
        self.assertIn("Name: right", done.stderr)

    def test_no_screens_is_an_error(self):
        done = self.run_on("Port:\n    Class: Audio\n")
        self.assertEqual(done.returncode, 1)
        self.assertIn("no screens", done.stderr)


if __name__ == "__main__":
    unittest.main()
