"""`--missing` completes a checkout with the downloaded libraries too, kept once in the shared store."""
# Ours: the store and hard links are this repository's
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from native_libs import build_native_libs as builder


class Fetched(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        root = Path(self.temp.name)
        self.out, self.shared = root / 'checkout' / 'macos-arm64', root / 'shared'
        self.out.mkdir(parents=True)
        self.downloads = []
        for patch in (mock.patch.object(builder, 'output_dir', return_value=self.out),
                      mock.patch.object(builder, 'shared_output_dir', lambda *p: self.shared.joinpath(*p)),
                      mock.patch.object(builder, 'fetched_files',
                                        lambda name, plat: ['libwgpu_native.a', 'wgpu_native.version']),
                      mock.patch.object(builder, 'fetched_libraries', lambda plat: ['wgpu_native']),
                      mock.patch.object(builder, 'fetched_key', lambda name, plat: 'pin1'),
                      mock.patch.object(builder, 'fetch_library', self.download)):
            patch.start()
            self.addCleanup(patch.stop)

    def download(self, name, plat, target):
        self.downloads.append(name)
        for file in builder.fetched_files(name, plat):
            (target / file).write_text('downloaded', encoding='utf-8')

    def test_a_checkout_without_the_download_is_missing_it(self):
        self.assertEqual(builder.missing_fetched('macos-arm64'), ['wgpu_native'])

    def test_the_download_is_made_once_and_linked_into_each_checkout(self):
        builder.complete_fetched('wgpu_native', 'macos-arm64')
        self.assertEqual(builder.missing_fetched('macos-arm64'), [])
        other = self.out.parent / 'other'
        other.mkdir()
        with mock.patch.object(builder, 'output_dir', return_value=other):
            self.assertEqual(builder.missing_fetched('macos-arm64'), ['wgpu_native'])
            builder.complete_fetched('wgpu_native', 'macos-arm64')
            self.assertEqual(builder.missing_fetched('macos-arm64'), [])
        self.assertEqual(self.downloads, ['wgpu_native'])
        self.assertTrue((other / 'libwgpu_native.a').samefile(self.out / 'libwgpu_native.a'))

    def test_another_pin_is_missing_again(self):
        builder.complete_fetched('wgpu_native', 'macos-arm64')
        with mock.patch.object(builder, 'fetched_key', lambda name, plat: 'pin2'):
            self.assertEqual(builder.missing_fetched('macos-arm64'), ['wgpu_native'])


if __name__ == '__main__':
    unittest.main()
