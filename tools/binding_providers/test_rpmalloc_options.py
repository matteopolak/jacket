"""Independent profile selection requirements for the reviewed cache option."""

import unittest
from itertools import product

from binding_providers.rpmalloc_profiles import PROFILES, callbacks_module, heap_module
from toolkit.repo import ROOT


class CacheProfiles(unittest.TestCase):
    def test_profiles_cover_every_built_cache_combination(self):
        for raw, heaps in ((False, True), (True, False), (True, True)):
            for stats in (True, False):
                matching = [p for p in PROFILES if (p['raw'], p['public_heaps'], p['statistics']) ==
                            (raw, heaps, stats)]
                self.assertEqual({(p['options'].get('ENABLE_THREAD_CACHE', 1),
                                   p['options']['ENABLE_GLOBAL_CACHE']) for p in matching},
                                 {(0, 0), (1, 0), (1, 1)})

    def test_each_storage_profile_has_real_global_cache_selections(self):
        for raw, heaps in ((False, True), (True, False), (True, True)):
            for stats in (True, False):
                matching = [p for p in PROFILES if (p['raw'], p['public_heaps'], p['statistics']) ==
                            (raw, heaps, stats)]
                self.assertEqual({p['options'].get('ENABLE_GLOBAL_CACHE', 1) for p in matching}, {0, 1})
                self.assertEqual(len({p['sdk'] for p in matching}), len(matching))
                self.assertEqual(len({p['callback_prefix'] for p in matching}), len(matching))

    def test_the_statistics_and_the_checks_turn_off_in_any_combination(self):
        built = {(p['statistics'], p['assertions'], p['validation']) for p in PROFILES
                 if not p['raw'] and p['global_cache'] and p['thread_cache'] and not p['adaptive']}
        self.assertEqual(built, set(product((True, False), repeat=3)))

    def test_the_modules_are_what_the_profiles_write(self):
        for name, written in (('rpmalloc-heaps', heap_module()), ('rpmalloc-callbacks', callbacks_module())):
            module = ROOT / 'stdlib/internal/bindings' / name / 'module.jai'
            with self.subTest(name):
                # jaifmt lays the text out afterwards.
                self.assertEqual(''.join(module.read_text(encoding='utf-8').split()), ''.join(written.split()))


if __name__ == '__main__':
    unittest.main()
