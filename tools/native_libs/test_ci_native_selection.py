"""Which probes `build_ci_native_bindings.py` builds for a `--library` selection."""

# Ours: the selection of probes the pre-push check asks for, so it fetches only their archives.

import unittest

from native_libs import build_ci_native_bindings as producer


class SelectionTests(unittest.TestCase):
    def setUp(self):
        self.libraries, self.profiles, _ = producer.selected_libraries()

    def test_no_selection_builds_every_probe(self):
        libraries, profiles, abi, counters = producer.select(None, self.libraries, self.profiles)
        self.assertEqual((libraries, profiles, abi, counters), (self.libraries, self.profiles, True, True))

    def test_a_library_builds_alone(self):
        self.assertEqual(producer.select(["stb_image"], self.libraries, self.profiles), (["stb_image"], [], False, False))

    def test_a_selection_fetches_no_sdl_archive_unless_it_names_an_sdl_probe(self):
        for name in ["stb_image", "lz4", "abi_probe", "rpmalloc_live_config_probe"]:
            chosen = producer.select([name], self.libraries, self.profiles)[0]
            self.assertFalse([c for c in chosen if c.startswith("sdl")], name)

    def test_the_abi_probe_brings_the_sources_it_includes(self):
        libraries, _, abi, counters = producer.select(["abi_probe"], self.libraries, self.profiles)
        self.assertEqual((libraries, abi, counters), (sorted(producer.ABI_PROBE_LIBRARIES), True, False))

    def test_the_counter_probes_bring_the_rpmalloc_profiles(self):
        libraries, profiles, abi, counters = producer.select(["rpmalloc_adaptive_probe"], self.libraries, self.profiles)
        self.assertEqual((profiles, abi, counters), (self.profiles, False, True))
        self.assertTrue(all(p["sdk"] in libraries for p in self.profiles))

    def test_an_unknown_name_is_refused(self):
        with self.assertRaises(ValueError):
            producer.select(["no_such_probe"], self.libraries, self.profiles)


if __name__ == "__main__":
    unittest.main()
