import errno
import os
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import fetch_upstreams


class LinkFolderTests(unittest.TestCase):
    def test_a_relative_symlink_is_made_where_allowed(self):
        with tempfile.TemporaryDirectory() as folder:
            base = Path(folder).resolve()
            (base / 'target').mkdir()
            (base / 'sub').mkdir()
            fetch_upstreams.link_folder(base / 'sub' / 'link', base / 'target')
            self.assertFalse(os.path.isabs(os.readlink(base / 'sub' / 'link')))

    def test_the_link_resolves_when_its_folder_is_reached_through_a_symlink(self):
        # macOS temporary folders live under /var, a symlink to /private/var: `..` steps taken
        # from the link's real folder must still reach the target.
        with tempfile.TemporaryDirectory() as folder:
            base = Path(folder).resolve()
            (base / 'deep' / 'real' / 'work').mkdir(parents=True)
            (base / 'alias').symlink_to(base / 'deep' / 'real', target_is_directory=True)
            (base / 'target').mkdir()
            (base / 'target' / 'a.jai').write_text('a')
            fetch_upstreams.link_folder(base / 'alias' / 'work' / 'link', base / 'target')
            self.assertEqual((base / 'alias' / 'work' / 'link' / 'a.jai').read_text(), 'a')

    def test_a_target_on_another_drive_is_linked_by_its_absolute_path(self):
        drives = {'/work/links': 'D:', '/cache/target': 'C:'}
        with mock.patch.object(os.path, 'splitdrive', lambda text: (drives.get(text, ''), text)):
            self.assertEqual(
                fetch_upstreams.link_target(Path('/work/links/link'), Path('/cache/target')),
                str(Path('/cache/target').resolve()))

    def test_without_the_symlink_privilege_a_copy_is_made_not_an_absolute_junction(self):
        with tempfile.TemporaryDirectory() as folder:
            base = Path(folder).resolve()
            (base / 'target').mkdir()
            (base / 'target' / 'a.jai').write_text('a')
            error = OSError(errno.EPERM, 'privilege')
            error.winerror = fetch_upstreams.ERROR_PRIVILEGE_NOT_HELD
            with mock.patch.object(Path, 'symlink_to', side_effect=error):
                fetch_upstreams.link_folder(base / 'link', base / 'target')
                fetch_upstreams.link_folder(base / 'link', base / 'target')  # again over the copy
            self.assertFalse((base / 'link').is_symlink())
            self.assertEqual((base / 'link' / 'a.jai').read_text(), 'a')


class CloneTests(unittest.TestCase):
    def test_a_stalled_clone_leaves_no_cache_behind(self):
        import subprocess

        with tempfile.TemporaryDirectory() as folder:
            cache = Path(folder) / 'owner--repo.git'

            def stall(command, **options):
                self.assertEqual(options['timeout'], fetch_upstreams.CLONE_TIMEOUT)
                Path(command[-1]).mkdir()
                raise subprocess.TimeoutExpired(command, options['timeout'])

            with mock.patch.object(subprocess, 'run', stall), self.assertRaises(subprocess.TimeoutExpired):
                fetch_upstreams.clone_bare('owner/repo', cache)
            self.assertFalse(cache.exists())


if __name__ == '__main__':
    unittest.main()


class RemoveUnpinnedTests(unittest.TestCase):
    def test_files_outside_the_pinned_tree_go_and_links_and_their_targets_stay(self):
        with tempfile.TemporaryDirectory() as folder:
            base = Path(folder).resolve()
            repo, other = base / 'owner--repo', base / 'owner--dep'
            (repo / 'src').mkdir(parents=True)
            (repo / 'src' / 'main.jai').write_text('main')
            (repo / 'vendor' / '.build').mkdir(parents=True)
            (repo / 'vendor' / '.build' / 'lib.o').write_text('built')
            (repo / 'vendor' / 'lib.a').write_text('built')
            (other / 'module.jai').parent.mkdir(parents=True)
            (other / 'module.jai').write_text('dep')
            (repo / 'modules').mkdir()
            (repo / 'modules' / 'dep').symlink_to(other, target_is_directory=True)

            fetch_upstreams.remove_unpinned(repo, {'src/main.jai'})

            self.assertTrue((repo / 'src' / 'main.jai').exists())
            self.assertFalse((repo / 'vendor').exists())
            self.assertTrue((repo / 'modules' / 'dep').is_symlink())
            self.assertEqual((other / 'module.jai').read_text(), 'dep')


class PinRevisionTests(unittest.TestCase):
    def test_an_update_moves_a_pin_to_the_head_but_a_submodule_dependency_to_its_consumers_commit(self):
        held, head, old = "a" * 40, "b" * 40, {"revision": "c" * 40}
        with (
            mock.patch.object(fetch_upstreams, "SUBMODULE_REVISIONS", {"o/held": held}),
            mock.patch.object(fetch_upstreams, "remote_head", return_value=head),
        ):
            self.assertEqual(fetch_upstreams.pin_revision("o/free", old, True), head)
            self.assertEqual(fetch_upstreams.pin_revision("o/held", old, True), held)
            self.assertEqual(fetch_upstreams.pin_revision("o/held", old, False), old["revision"])
            self.assertEqual(fetch_upstreams.pin_revision("o/free", old, False), old["revision"])
            self.assertEqual(fetch_upstreams.pin_revision("o/held", None, False), held)
            self.assertIsNone(fetch_upstreams.pin_revision("o/free", None, False))
