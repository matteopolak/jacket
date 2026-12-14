"""Setup commands of the sweep cases run on macOS and Linux, so they must mean the same on both."""

import unittest

from corpus import upstream_manifest


def setup_commands(case: dict):
    for command in case.get("setup", []):
        if isinstance(command, list):
            yield command


class PortableSetup(unittest.TestCase):
    def test_in_place_sed_edits_attach_the_backup_suffix_to_the_flag(self):
        # `sed -i EXPR` is a script on GNU sed and a backup suffix on BSD sed, and `sed -i ""` fails on GNU sed:
        # `-i.bak` is the one spelling both read the same way.
        manifest = upstream_manifest.MANIFEST
        wrong = [
            case["id"]
            for case in upstream_manifest.cases(manifest)
            for command in setup_commands(case)
            if command[:1] == ["sed"] and any(flag == "-i" for flag in command[1:2])
        ]
        self.assertEqual(wrong, [])


if __name__ == "__main__":
    unittest.main()
