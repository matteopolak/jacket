import json
import unittest
import zipfile

import winmd
from toolkit.download import cache_dir
from toolkit.repo import ROOT


def pinned_winmd():
    """The winmd file of the pinned win32metadata release, or None when it was never downloaded."""
    source = json.loads((ROOT / 'tools/native_bindings/dependencies.json').read_text())['win32metadata']
    package = cache_dir() / 'pinned' / source['archive']['sha256']
    if not package.exists():
        return None
    with zipfile.ZipFile(package) as unzip:
        return unzip.read(source['winmd'])


class OptionalParameters(unittest.TestCase):
    def test_read_file_marks_its_overlapped_parameter_optional(self):
        data = pinned_winmd()
        if data is None:
            self.skipTest('the pinned win32metadata release is not downloaded')
        found = winmd.optional_parameters(data)
        self.assertEqual(found['ReadFile'], ['lpBuffer', 'lpNumberOfBytesRead', 'lpOverlapped'])
        self.assertEqual(found['CloseHandle'], [])


if __name__ == '__main__':
    unittest.main()
