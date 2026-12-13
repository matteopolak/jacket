import unittest

import check_glibc_floor as floor

# `readelf -V -W` of a jailint built on Ubuntu 24.04, shortened.
LISTING = """
Version symbols section '.gnu.version' contains 300 entries:
  000:   0 (*local*)       2 (GLIBC_2.34)    3 (GLIBC_2.2.5)
Version needs section '.gnu.version_r' contains 2 entries:
 Addr: 0x0000000000001520  Offset: 0x00001520  Link: 8 (.dynstr)
  000000: Version: 1  File: libgcc_s.so.1  Cnt: 1
  0x0040:   Name: GCC_4.2.0  Flags: none  Version: 27
  0x0020: Version: 1  File: libc.so.6  Cnt: 4
  0x0080:   Name: GLIBC_2.2.5  Flags: none  Version: 3
  0x0090:   Name: GLIBC_2.3.4  Flags: none  Version: 7
  0x00a0:   Name: GLIBC_2.34  Flags: none  Version: 2
  0x00b0:   Name: GLIBC_2.39  Flags: WEAK  Version: 14
"""


class Floor(unittest.TestCase):
    def test_versions_come_from_the_needs_section_only(self):
        self.assertEqual(
            floor.versions(LISTING), {(2, 2, 5), (2, 3, 4), (2, 34), (2, 39)}
        )

    def test_a_weak_version_past_the_floor_fails(self):
        self.assertEqual(floor.too_new(LISTING, (2, 35)), [(2, 39)])

    def test_versions_up_to_the_floor_pass(self):
        self.assertEqual(
            floor.too_new(LISTING.replace("GLIBC_2.39", "GLIBC_2.35"), (2, 35)), []
        )


if __name__ == "__main__":
    unittest.main()
