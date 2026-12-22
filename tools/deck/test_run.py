#!/usr/bin/env python3
"""Tests of run.py and patch_gamescope.py that need no Docker: python3 tools/deck/test_run.py"""

import unittest

import patch_gamescope
import run


class Deck(unittest.TestCase):
    def test_every_engine_example_of_gui_smoke_is_run(self):
        engine = {app.name for app in run.apps.APPS if app.name.startswith("engine-")}
        self.assertEqual(engine, set(run.ENGINE))

    def test_every_selected_example_exists(self):
        for app in [*run.selected_apps(), run.PROBE]:
            self.assertTrue(run.apps.exists(run.ROOT, app), app.source)

    def test_the_runtime_is_pinned_by_digest(self):
        image = run.pristine_image()
        self.assertIn("steamrt4/platform@sha256:", image)
        device = (run.HERE / "device.Dockerfile").read_text(encoding="utf-8")
        self.assertIn("debian:trixie@sha256:", device)

    def test_a_missing_library_is_reported(self):
        report = "== a\n\tlibc.so.6 => /lib/libc.so.6 (0x1)\n\tlibfoo.so.1 => not found\n"
        self.assertEqual(run.missing_libraries(report), ["libfoo.so.1 => not found"])
        newer = "== b\n./b: /lib/libc.so.6: version `GLIBC_2.43' not found (required by ./b)\n"
        self.assertEqual(len(run.missing_libraries(newer)), 1)

    def test_a_changed_gamescope_source_is_refused(self):
        source = "".join(old for old, _ in patch_gamescope.CHANGES)
        self.assertNotIn("VK_EXT_physical_device_drm", patch_gamescope.patch(source))
        with self.assertRaises(SystemExit):
            patch_gamescope.patch("something else")


if __name__ == "__main__":
    unittest.main()
