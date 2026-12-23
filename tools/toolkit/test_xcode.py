import json
import tempfile
import unittest
from pathlib import Path

from toolkit import xcode


class RequireSdk(unittest.TestCase):
    def sdk(self, tmp, version):
        folder = Path(tmp) / 'MacOSX.sdk'
        folder.mkdir()
        if version:
            (folder / 'SDKSettings.json').write_text(json.dumps({'Version': version}), encoding='utf-8')
        return str(folder)

    def test_the_pinned_sdk_passes(self):
        with tempfile.TemporaryDirectory() as tmp:
            xcode.require_sdk(self.sdk(tmp, '15.5'), '15.5')

    def test_another_sdk_stops_with_the_xcode_to_select(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self.assertRaises(SystemExit) as stop:
                xcode.require_sdk(self.sdk(tmp, '27.2'), '15.5')
        message = str(stop.exception)
        self.assertIn(f'Xcode {xcode.pinned()}', message)
        self.assertIn(xcode.developer_dir(xcode.pinned()), message)
        self.assertIn('SDK 27.2', message)

    def test_a_folder_that_is_not_an_sdk_stops_too(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self.assertRaises(SystemExit) as stop:
                xcode.require_sdk(self.sdk(tmp, None), '15.5')
        self.assertIn('not a macOS SDK', str(stop.exception))


class SdkHash(unittest.TestCase):
    def sdk(self, tmp):
        folder = Path(tmp) / 'MacOSX.sdk'
        (folder / 'usr/include').mkdir(parents=True)
        (folder / 'usr/include/stdio.h').write_text('int puts(const char *);\n', encoding='utf-8')
        headers = folder / 'System/Library/Frameworks/AppKit.framework/Headers'
        headers.mkdir(parents=True)
        (headers / 'NSWindow.h').write_text('@interface NSWindow @end\n', encoding='utf-8')
        (folder / 'System/Library/Frameworks/AppKit.framework/AppKit.tbd').write_text('not a header', encoding='utf-8')
        (folder / 'SDKSettings.json').write_text(json.dumps({'Version': '15.5'}), encoding='utf-8')
        return folder

    def test_the_digest_follows_the_headers_the_generator_reads(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = self.sdk(tmp)
            first = xcode.headers_digest(folder)
            self.assertEqual(len(first), 64)
            (folder / 'System/Library/Frameworks/AppKit.framework/AppKit.tbd').write_text('another stub', encoding='utf-8')
            self.assertEqual(xcode.headers_digest(folder), first)
            (folder / 'usr/include/stdio.h').write_text('int puts(const char *s);\n', encoding='utf-8')
            self.assertNotEqual(xcode.headers_digest(folder), first)

    def test_a_renamed_header_changes_the_digest(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = self.sdk(tmp)
            first = xcode.headers_digest(folder)
            header = folder / 'System/Library/Frameworks/AppKit.framework/Headers/NSWindow.h'
            header.rename(header.with_name('NSPanel.h'))
            self.assertNotEqual(xcode.headers_digest(folder), first)

    def test_a_digest_that_differs_stops_with_both(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = self.sdk(tmp)
            digest = xcode.headers_digest(folder)
            xcode.require_sdk_hash(folder, digest)
            with self.assertRaises(SystemExit) as stop:
                xcode.require_sdk_hash(folder, '0' * 64)
        self.assertIn(digest, str(stop.exception))
        self.assertIn('0' * 64, str(stop.exception))


if __name__ == '__main__':
    unittest.main()
