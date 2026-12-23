import errno
import os
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import fetch_upstreams


class RemoveTreeTests(unittest.TestCase):
    def test_read_only_files_are_removed_where_the_system_refuses_to_delete_them(self):
        # Git writes its packs read-only, and Windows will not delete a read-only file.
        with tempfile.TemporaryDirectory() as folder:
            tree = Path(folder) / 'cache.partial'
            (tree / 'objects').mkdir(parents=True)
            pack = tree / 'objects' / 'a.pack'
            pack.write_text('x', encoding='utf-8')
            pack.chmod(0o444)
            real_remove = os.remove

            def refuse_read_only(path, *args, **kwargs):
                if not os.access(path, os.W_OK):
                    raise PermissionError(errno.EACCES, 'read-only', path)
                real_remove(path, *args, **kwargs)

            with mock.patch.object(os, 'remove', refuse_read_only), mock.patch.object(os, 'unlink', refuse_read_only):
                fetch_upstreams.remove_tree(tree)
            self.assertFalse(tree.exists())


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
            (base / 'target' / 'a.jai').write_text('a', encoding='utf-8')
            fetch_upstreams.link_folder(base / 'alias' / 'work' / 'link', base / 'target')
            self.assertEqual((base / 'alias' / 'work' / 'link' / 'a.jai').read_text(encoding='utf-8'), 'a')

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
            (base / 'target' / 'a.jai').write_text('a', encoding='utf-8')
            error = OSError(errno.EPERM, 'privilege')
            error.winerror = fetch_upstreams.ERROR_PRIVILEGE_NOT_HELD
            with mock.patch.object(Path, 'symlink_to', side_effect=error):
                fetch_upstreams.link_folder(base / 'link', base / 'target')
                fetch_upstreams.link_folder(base / 'link', base / 'target')  # again over the copy
            self.assertFalse((base / 'link').is_symlink())
            self.assertEqual((base / 'link' / 'a.jai').read_text(encoding='utf-8'), 'a')

    def test_a_scratch_folder_gets_a_junction_instead_of_a_copy_without_the_privilege(self):
        with tempfile.TemporaryDirectory() as folder:
            base = Path(folder).resolve()
            (base / 'target').mkdir()
            error = OSError(errno.EPERM, 'privilege')
            error.winerror = fetch_upstreams.ERROR_PRIVILEGE_NOT_HELD
            with (
                mock.patch.object(Path, 'symlink_to', side_effect=error),
                mock.patch.object(fetch_upstreams, 'make_junction') as junction,
            ):
                fetch_upstreams.link_folder(base / 'link', base / 'target', junction=True)
            junction.assert_called_once_with(base / 'link', base / 'target')
            self.assertFalse((base / 'link').exists())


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




class RemoveUnpinnedTests(unittest.TestCase):
    def test_files_outside_the_pinned_tree_go_and_links_and_their_targets_stay(self):
        with tempfile.TemporaryDirectory() as folder:
            base = Path(folder).resolve()
            repo, other = base / 'owner--repo', base / 'owner--dep'
            (repo / 'src').mkdir(parents=True)
            (repo / 'src' / 'main.jai').write_text('main', encoding='utf-8')
            (repo / 'vendor' / '.build').mkdir(parents=True)
            (repo / 'vendor' / '.build' / 'lib.o').write_text('built', encoding='utf-8')
            (repo / 'vendor' / 'lib.a').write_text('built', encoding='utf-8')
            (other / 'module.jai').parent.mkdir(parents=True)
            (other / 'module.jai').write_text('dep', encoding='utf-8')
            (repo / 'modules').mkdir()
            (repo / 'modules' / 'dep').symlink_to(other, target_is_directory=True)

            fetch_upstreams.remove_unpinned(repo, {'src/main.jai'})

            self.assertTrue((repo / 'src' / 'main.jai').exists())
            self.assertFalse((repo / 'vendor').exists())
            self.assertTrue((repo / 'modules' / 'dep').is_symlink())
            self.assertEqual((other / 'module.jai').read_text(encoding='utf-8'), 'dep')


class PinRevisionTests(unittest.TestCase):
    def test_an_update_moves_a_pin_to_the_head_but_a_submodule_dependency_to_its_consumers_commit(self):
        held, head, old, consumer_head = "a" * 40, "b" * 40, {"revision": "c" * 40}, "d" * 40
        links = []

        def gitlink(consumer, revision, path):
            links.append((consumer, revision, path))
            return held

        with (
            mock.patch.object(fetch_upstreams, "SUBMODULE_SOURCES", {"o/held": ("o/consumer", "mods/held")}),
            mock.patch.object(fetch_upstreams, "remote_head", side_effect=lambda repo: head if repo == "o/free" else consumer_head),
            mock.patch.object(fetch_upstreams, "gitlink_commit", side_effect=gitlink),
        ):
            self.assertEqual(fetch_upstreams.pin_revision("o/free", old, True), head)
            self.assertEqual(fetch_upstreams.pin_revision("o/held", old, True), held)
            self.assertEqual(links[-1], ("o/consumer", consumer_head, "mods/held"))
            self.assertEqual(fetch_upstreams.pin_revision("o/held", old, False), old["revision"])
            self.assertEqual(fetch_upstreams.pin_revision("o/free", old, False), old["revision"])
            pins = {"o/consumer": {"revision": "e" * 40}}
            self.assertEqual(fetch_upstreams.pin_revision("o/held", None, False, pins), held)
            self.assertEqual(links[-1], ("o/consumer", "e" * 40, "mods/held"))
            self.assertIsNone(fetch_upstreams.pin_revision("o/free", None, False))


class GitlinkTests(unittest.TestCase):
    def test_the_commit_a_consumer_records_for_a_submodule_is_read_from_its_tree(self):
        commit = "f" * 40
        entry = f"160000 commit {commit}\tmodules/dep"
        with (
            mock.patch.object(fetch_upstreams, "ensure_commit", return_value=Path("cache")),
            mock.patch.object(fetch_upstreams, "git", return_value=entry),
        ):
            self.assertEqual(fetch_upstreams.gitlink_commit("o/c", "a" * 40, "modules/dep"), commit)
        with (
            mock.patch.object(fetch_upstreams, "ensure_commit", return_value=Path("cache")),
            mock.patch.object(fetch_upstreams, "git", return_value="100644 blob " + commit + "\tmodules/dep"),
        ):
            with self.assertRaises(ValueError):
                fetch_upstreams.gitlink_commit("o/c", "a" * 40, "modules/dep")


class PinnedBlobsTests(unittest.TestCase):
    """`pinned_blobs` reads sizes from the blobless cache without a fetch per blob: the missing blobs
    come in one batch first, and only blobs of the revision's files are fetched."""

    TREE = {"a.jai": "a" * 40, "big.dat": "b" * 40, "c.jai": "c" * 40}
    HISTORY_ONLY = "d" * 40  # a blob of an older commit, not in the revision's tree

    def run_pinned(self, missing):
        sizes = {"a.jai": 100, "big.dat": 20 * 1024 * 1024, "c.jai": 200}
        calls = []

        def fake_git(cache, *args):
            calls.append(args)
            if args[0] == "ls-tree":
                entries = [
                    f"100644 blob {oid} {sizes[path]:>8}\t{path}" if "-l" in args else f"100644 blob {oid}\t{path}"
                    for path, oid in self.TREE.items()
                ]
                return "\0".join(entries) + "\0"
            if args[0] == "rev-list":
                return "\n".join(f"?{oid}" for oid in missing)
            raise AssertionError(args)

        with (
            mock.patch.object(fetch_upstreams, "git", side_effect=fake_git),
            mock.patch.object(fetch_upstreams, "git_network") as run,
        ):
            pinned = fetch_upstreams.pinned_blobs(Path("cache.git"), "owner/repo", "f" * 40)
        return pinned, calls, run

    def test_missing_blobs_of_the_tree_are_fetched_in_one_batch_before_sizes_are_read(self):
        missing = [self.TREE["a.jai"], self.TREE["big.dat"], self.HISTORY_ONLY]
        pinned, calls, run = self.run_pinned(missing)
        run.assert_called_once()
        self.assertEqual(
            run.call_args.kwargs["input"],
            f"{self.TREE['a.jai']}\n{self.TREE['big.dat']}\n".encode(),
        )
        # Bytes, not text: a text pipe writes CRLF on Windows and git reads the CR as part of the id.
        self.assertFalse(run.call_args.kwargs.get("text"))
        self.assertIn("--stdin", run.call_args.args[0])
        # A negotiating fetch tells GitHub the clone holds the commit, and it then sends none of its blobs.
        self.assertIn("fetch.negotiationAlgorithm=noop", run.call_args.args[0])
        size_read = next(i for i, args in enumerate(calls) if "-l" in args)
        self.assertEqual(calls[0][0], "ls-tree")
        self.assertLess(size_read, len(calls))
        # The size check still drops the file over the cap and keeps the rest.
        self.assertEqual(pinned, {"a.jai": self.TREE["a.jai"], "c.jai": self.TREE["c.jai"]})

    def test_nothing_is_fetched_when_the_cache_has_every_blob_of_the_tree(self):
        pinned, _calls, run = self.run_pinned([self.HISTORY_ONLY])
        run.assert_not_called()
        self.assertEqual(sorted(pinned), ["a.jai", "c.jai"])


if __name__ == '__main__':
    unittest.main()
