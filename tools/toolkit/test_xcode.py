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
            (folder / 'SDKSettings.json').write_text(json.dumps({'Version': version}))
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


if __name__ == '__main__':
    unittest.main()
