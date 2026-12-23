"""A wasm platform gets static archives of the libraries that have a `wasm` section, from any host."""

import unittest

from native_libs import build_native_libs as builder
from toolkit.platforms import WASM_TARGETS


class WasmNativeLibs(unittest.TestCase):
    def test_each_memory_width_has_a_platform(self):
        self.assertEqual(WASM_TARGETS, {"wasm-wasm32": "wasm32", "wasm-wasm64": "wasm64"})

    def test_only_libraries_with_a_wasm_section_are_built(self):
        manifest = builder.load_manifest()
        for platform in WASM_TARGETS:
            files = builder.shipped_files(manifest, platform)
            self.assertIn("libfreetype.a", files)
            self.assertNotIn("libmbedtls.a", files)
            self.assertFalse([f for f in files if f.endswith((".so", ".dylib", ".dll"))])

    def test_a_wasm_platform_is_accepted_from_any_host(self):
        self.assertTrue(builder.is_cross_platform("wasm-wasm32"))
        self.assertTrue(builder.is_cross_platform("wasm-wasm64"))

    def test_a_change_to_the_wasm_support_rebuilds_a_wasm_library(self):
        manifest = builder.load_manifest()
        key = builder.library_key("freetype", manifest, "wasm-wasm32")
        original = builder.WASM_SUPPORT
        try:
            builder.WASM_SUPPORT = original.parent  # another folder: other files, other hashes
            self.assertNotEqual(builder.library_key("freetype", manifest, "wasm-wasm32"), key)
        finally:
            builder.WASM_SUPPORT = original


if __name__ == "__main__":
    unittest.main()
