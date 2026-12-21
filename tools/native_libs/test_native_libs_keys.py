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
        (self.root / 'native' / 'glue.c').write_text('int glue(void) { return 1; }\n', encoding='utf-8')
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
            }}), encoding='utf-8')

    def built(self, *names):
        for name in names:
            for file in ('lib%s.a' % name, 'lib%s.so' % name):
                (self.out / file).write_text('built', encoding='utf-8')
            builder.record_key(name, self.out)

    def test_a_library_built_from_these_sources_is_not_missing(self):
        self.built('zlib', 'glue')
        self.assertEqual(builder.missing('linux-x64'), [])

    def test_a_library_without_a_key_is_rebuilt(self):
        for file in ('libzlib.a', 'libzlib.so'):
            (self.out / file).write_text('built elsewhere', encoding='utf-8')
        self.built('glue')
        self.assertEqual(builder.missing('linux-x64'), ['zlib'])

    def test_another_pinned_revision_is_missing(self):
        self.built('zlib', 'glue')
        self.write_manifest('2.0')
        self.assertEqual(builder.missing('linux-x64'), ['zlib'])

    def test_another_revision_of_a_repo_source_is_missing(self):
        self.built('zlib', 'glue')
        (self.root / 'native' / 'glue.c').write_text('int glue(void) { return 2; }\n', encoding='utf-8')
        self.assertEqual(builder.missing('linux-x64'), ['glue'])

    def test_a_prebuilt_only_library_has_a_key(self):
        manifest = {'sources': {'sdl2': {'revision': '1'}},
                    'libraries': {'sdl2': {'prebuilt': {'windows-x64': {'source': 'sdl2', 'files': {}}}}}}
        key = builder.library_key('sdl2', manifest)
        manifest['sources']['sdl2']['revision'] = '2'
        self.assertNotEqual(builder.library_key('sdl2', manifest), key)


class Checkouts(unittest.TestCase):
    """Checkouts at other revisions build side by side: each has its own folder, and the builds sit in one store."""

    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.base = Path(self.temp.name)
        self.manifest = self.base / 'sources.json'
        self.manifest.write_text(json.dumps({'sources': {}, 'libraries': {
            'glue': {'source': 'repo', 'local': 'native', 'units': [], 'local_units': ['glue.c']}}}), encoding='utf-8')
        self.builds = 0

    def checkout(self, name, text):
        root = self.base / name
        (root / 'native').mkdir(parents=True)
        (root / 'native' / 'glue.c').write_text(text, encoding='utf-8')
        return root

    def build(self, name, lib, src, out, plat):
        self.builds += 1
        for file in ('libglue.a', 'libglue.so'):
            (out / file).write_text('built from ' + (self.root / 'native' / 'glue.c').read_text(encoding='utf-8'), encoding='utf-8')

    def run_in(self, root, *args):
        self.root = root
        view = root / 'target' / 'native-libs' / 'linux-x64'
        with mock.patch.object(builder, 'MANIFEST', self.manifest), mock.patch.object(builder, 'ROOT', root), \
                mock.patch.object(builder, 'host_platform', return_value='linux-x64'), \
                mock.patch.object(builder, 'output_dir', return_value=view), \
                mock.patch.object(builder, 'store_dir', side_effect=lambda plat, name, key: self.base / 'store' / plat / name / key), \
                mock.patch.object(builder, 'build', side_effect=self.build), \
                mock.patch('sys.argv', ['build_native_libs.py', *args]):
            builder.main()
            return view, builder.missing('linux-x64')

    def test_checkouts_at_other_revisions_keep_their_own_builds(self):
        one, two = self.checkout('one', 'int glue(void) { return 1; }\n'), self.checkout('two', 'int glue(void) { return 2; }\n')
        view_one, _ = self.run_in(one, '--missing')
        view_two, _ = self.run_in(two, '--missing')
        self.assertNotEqual((view_one / 'libglue.a').read_text(encoding='utf-8'), (view_two / 'libglue.a').read_text(encoding='utf-8'))
        self.assertEqual(self.run_in(one, '--missing')[1], [])
        self.assertEqual(self.run_in(two, '--missing')[1], [])
        self.assertEqual(self.builds, 2)

    def test_a_fresh_checkout_at_a_built_revision_reuses_the_store(self):
        text = 'int glue(void) { return 1; }\n'
        self.run_in(self.checkout('one', text), '--missing')
        view, missing = self.run_in(self.checkout('two', text), '--missing')
        self.assertEqual((missing, self.builds), ([], 1))
        self.assertTrue((view / 'libglue.so').is_file())


if __name__ == '__main__':
    unittest.main()
