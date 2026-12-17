"""The shared native-libs folder notices libraries built from other sources, as by a worktree at another revision."""
import json
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from native_libs import build_native_libs as builder


class Keys(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        (self.root / 'native').mkdir()
        (self.root / 'native' / 'glue.c').write_text('int glue(void) { return 1; }\n')
        self.manifest = self.root / 'sources.json'
        self.write_manifest('1.0')
        self.out = self.root / 'out' / 'linux-x64'
        self.out.mkdir(parents=True)
        for patch in (mock.patch.object(builder, 'MANIFEST', self.manifest),
                      mock.patch.object(builder, 'ROOT', self.root),
                      mock.patch.object(builder, 'output_dir', return_value=self.out)):
            patch.start()
            self.addCleanup(patch.stop)

    def write_manifest(self, revision):
        self.manifest.write_text(json.dumps({
            'sources': {'zlib': {'repository': 'madler/zlib', 'revision': revision, 'files': {}}},
            'libraries': {
                'zlib': {'source': 'zlib', 'units': ['zlib.c']},
                'glue': {'source': 'repo', 'local': 'native', 'units': [], 'local_units': ['glue.c']},
            }}))

    def built(self, *names):
        for name in names:
            for file in ('lib%s.a' % name, 'lib%s.so' % name):
                (self.out / file).write_text('built')
            builder.record_key(name, self.out)

    def test_a_library_built_from_these_sources_is_not_missing(self):
        self.built('zlib', 'glue')
        self.assertEqual(builder.missing('linux-x64'), [])

    def test_a_library_without_a_key_is_rebuilt(self):
        for file in ('libzlib.a', 'libzlib.so'):
            (self.out / file).write_text('built elsewhere')
        self.built('glue')
        self.assertEqual(builder.missing('linux-x64'), ['zlib'])

    def test_another_pinned_revision_is_missing(self):
        self.built('zlib', 'glue')
        self.write_manifest('2.0')
        self.assertEqual(builder.missing('linux-x64'), ['zlib'])

    def test_another_revision_of_a_repo_source_is_missing(self):
        self.built('zlib', 'glue')
        (self.root / 'native' / 'glue.c').write_text('int glue(void) { return 2; }\n')
        self.assertEqual(builder.missing('linux-x64'), ['glue'])

    def test_a_prebuilt_only_library_has_a_key(self):
        manifest = {'sources': {'sdl2': {'revision': '1'}},
                    'libraries': {'sdl2': {'prebuilt': {'windows-x64': {'source': 'sdl2', 'files': {}}}}}}
        key = builder.library_key('sdl2', manifest)
        manifest['sources']['sdl2']['revision'] = '2'
        self.assertNotEqual(builder.library_key('sdl2', manifest), key)


if __name__ == '__main__':
    unittest.main()
