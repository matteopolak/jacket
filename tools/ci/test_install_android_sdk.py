import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest import mock

import install_android_sdk
import pins


class Packages(unittest.TestCase):
    def test_the_pinned_versions_name_the_sdkmanager_packages(self):
        manifest = {
            "android_build_tools": "1.2.3",
            "android_platform": "9",
            "android_ndk": "4.5.6",
            "android_system_image": "8",
        }
        self.assertEqual(
            install_android_sdk.packages(manifest),
            [
                "build-tools;1.2.3",
                "platforms;android-9",
                "ndk;4.5.6",
                "system-images;android-8;default;x86_64",
            ],
        )

    def test_every_pin_the_installer_reads_is_in_pins_json(self):
        manifest = pins.load()
        for key in (
            "android_cmdline_tools",
            "android_platform_tools",
            "android_emulator",
            "android_build_tools",
            "android_platform",
            "android_ndk",
            "android_system_image",
            "bundletool",
        ):
            self.assertIn(key, manifest)
        for key in (
            "android_cmdline_tools",
            "android_platform_tools",
            "android_emulator",
            "bundletool",
        ):
            self.assertRegex(manifest[f"{key}_sha256"], r"^[0-9a-f]{64}$")


class Unpack(unittest.TestCase):
    def test_executable_bits_survive_and_the_root_is_replaced(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            archive = tmp / "a.zip"
            with zipfile.ZipFile(archive, "w") as zf:
                tool = zipfile.ZipInfo("top/bin/tool")
                tool.external_attr = 0o755 << 16
                zf.writestr(tool, "#!/bin/sh\n")
                zf.writestr("top/data.txt", "x")
            destination = tmp / "sdk" / "top"
            destination.mkdir(parents=True)
            (destination / "stale").write_text("old", encoding="utf-8")

            install_android_sdk.replace_tree(archive, "top", destination)

            self.assertTrue((destination / "bin" / "tool").stat().st_mode & 0o100)
            self.assertFalse((destination / "stale").exists())
            self.assertEqual((destination / "data.txt").read_text(encoding="utf-8"), "x")

    def test_another_host_is_refused_before_anything_is_fetched(self):
        with (
            mock.patch.object(install_android_sdk, "host_os", return_value="macos"),
            self.assertRaises(SystemExit) as raised,
        ):
            install_android_sdk.install(Path("/nonexistent"), pins.load())
        self.assertIn("Linux x86-64", str(raised.exception))


if __name__ == "__main__":
    unittest.main()
