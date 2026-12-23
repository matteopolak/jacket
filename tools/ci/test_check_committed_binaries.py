"""Tests of check_committed_binaries: programs and objects are told by their first bytes and found in the index."""

import struct
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(1, str(Path(__file__).resolve().parent))
import check_committed_binaries as check

PE = b"MZ" + bytes(0x3A) + struct.pack("<I", 0x40) + b"PE\0\0" + bytes(20)
COFF = struct.pack("<HHIIIHH", 0x8664, 3, 0, 0, 0, 0, 0)
BINARIES = {
    "ELF": [b"\x7fELF\x02\x01\x01" + bytes(9)],
    "Mach-O": [b"\xcf\xfa\xed\xfe" + bytes(28), b"\xfe\xed\xfa\xce" + bytes(24), b"\xca\xfe\xba\xbe\0\0\0\x02"],
    "PE": [PE, COFF, b"\0\0\xff\xff\x02\0\x64\x86" + bytes(48)],
    "wasm": [b"\0asm\x01\0\0\0"],
    "static library": [b"!<arch>\nfoo.o/"],
}


class Kind(unittest.TestCase):
    def test_programs_and_objects_are_told_by_their_first_bytes(self):
        for kind, samples in BINARIES.items():
            for data in samples:
                self.assertEqual(check.kind(data), kind, data[:8])

    def test_text_and_data_are_not_programs(self):
        for data in (b"", b"MZ is where a DOS header starts\n" * 4, b"d\x86 text", b"\x7fEL", b"\x89PNG\r\n\x1a\n",
                     b"\0\0\xff\xff\0\0", b"#!/bin/sh\n"):
            self.assertIsNone(check.kind(data), data[:8])


class Index(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.git("init", "-q")

    def git(self, *arguments):
        subprocess.run(["git", "-C", self.root, *arguments], check=True, capture_output=True)

    def write(self, name, data):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)

    def test_a_staged_program_is_named_with_the_way_to_unstage_it(self):
        self.write("tests/a b.txt", BINARIES["ELF"][0])
        self.write("notes.txt", b"words\n")
        self.git("add", ".")
        # What is staged counts, not what is in the folder now.
        self.write("tests/a b.txt", b"words\n")
        [error] = check.errors(self.root, kept={})
        self.assertIn("tests/a b.txt: ELF", error)
        self.assertIn('git restore --staged -- "tests/a b.txt"', error)

    def test_an_untracked_program_is_not_the_checks_business(self):
        self.write("out", BINARIES["ELF"][0])
        self.assertEqual(check.errors(self.root, kept={}), [])

    def test_a_kept_fixture_passes_and_one_that_is_gone_or_plain_is_an_error(self):
        self.write("fixture.lib", BINARIES["static library"][0])
        self.write("plain", b"words\n")
        self.git("add", ".")
        self.assertEqual(check.errors(self.root, kept={"fixture.lib": "read by a test"}), [])
        found = check.errors(self.root, kept={"fixture.lib": "r", "plain": "r", "gone": "r"})
        self.assertEqual([line.split(":")[0] for line in found], ["gone", "plain"])


if __name__ == "__main__":
    unittest.main()
