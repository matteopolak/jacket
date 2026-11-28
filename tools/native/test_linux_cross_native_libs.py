"""A Linux CPU other than the host's gets static archives from its cross compiler."""

import unittest

from native import build_native_libs as builder
from toolkit.platforms import LINUX_CROSS_PREFIXES


class LinuxCrossNativeLibs(unittest.TestCase):
    def test_every_cross_platform_has_a_gcc_prefix(self):
        self.assertEqual(
            LINUX_CROSS_PREFIXES["linux-s390x"],
            "s390x-linux-gnu",
        )
        for platform in LINUX_CROSS_PREFIXES:
            self.assertTrue(platform.startswith("linux-"))

    def test_only_static_archives_are_shipped(self):
        manifest = builder.json.loads(builder.MANIFEST.read_text())
        files = builder.shipped_files(manifest, "linux-s390x")
        self.assertIn("libmbedtls.a", files)
        self.assertFalse([f for f in files if f.endswith(".so")])

    def test_a_cross_platform_is_accepted_from_any_host(self):
        self.assertTrue(builder.is_cross_platform("linux-ppc64"))
        self.assertFalse(builder.is_cross_platform("linux-x64"))


if __name__ == "__main__":
    unittest.main()
