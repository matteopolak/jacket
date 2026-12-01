

import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from unittest import mock

from bench.sandbox import Sandbox, environment, is_launcher


class ProfileTests(unittest.TestCase):
    @unittest.skipIf(sys.platform == 'win32', 'Seatbelt profiles are macOS-only and ask getconf for the user temp folder')
    def test_the_profile_denies_the_network_and_writes_outside_the_given_paths(self):
        profile = Sandbox(reads=[Path('/opt/compiler')], writes=[Path('/scratch/run')]).seatbelt_profile()
        self.assertIn('(deny network*)', profile)
        self.assertIn('(deny file-write*)', profile)
        self.assertIn('(subpath "/opt/compiler")', profile)
        write_rule = next(line for line in profile.splitlines() if line.startswith('(allow file-write*'))
        self.assertIn('(subpath "/scratch/run")', write_rule)
        self.assertNotIn('/opt/compiler', write_rule)

    def test_bwrap_mounts_reads_read_only_and_drops_the_network(self):
        reads, writes = Path('/opt/compiler'), Path('/scratch/run')  # str() gives the host's separators
        arguments = Sandbox(reads=[reads], writes=[writes]).bwrap_arguments()
        self.assertIn('--unshare-net', arguments)
        self.assertIn(['--ro-bind', str(reads), str(reads)],
                      [arguments[i:i + 3] for i in range(len(arguments))])
        self.assertIn(['--bind', str(writes), str(writes)], [arguments[i:i + 3] for i in range(len(arguments))])


class LauncherTests(unittest.TestCase):
    def test_a_launcher_gets_the_sandbox_paths_as_arguments(self):
        sandbox = Sandbox(reads=[Path('/opt/data')], writes=[Path('/private/tmp/run')], loopback=True)
        command = sandbox.launcher_command(['/usr/local/libexec/lockdown/_c', '-x', 'main.jai'])
        self.assertEqual(command[0], '/usr/local/libexec/lockdown/_c')
        self.assertIn('--read=/opt/data', command)
        self.assertIn('--write=/private/tmp/run', command)
        self.assertIn('--loopback', command)
        self.assertEqual(command[command.index('--'):], ['--', '-x', 'main.jai'])

    def test_only_a_set_user_id_binary_of_another_user_is_a_launcher(self):
        self.assertFalse(is_launcher(Path(sys.executable)))
        self.assertFalse(is_launcher(Path('/no/such/binary')))


@unittest.skipUnless(sys.platform == 'darwin' and not Sandbox.available() and shutil.which('cc'),
                     'needs sandbox-exec and a C compiler')
class LauncherProgramTests(unittest.TestCase):
    """tools/lockdown/launcher.c built for a fake folder. Not set-user-ID here, so it runs as us; the sandbox is the same."""

    def setUp(self):
        self.root = Path(tempfile.mkdtemp()).resolve()
        self.addCleanup(shutil.rmtree, self.root)
        install, self.work, self.other = self.root / 'install', self.root / 'work', self.root / 'other'
        for folder in (install / 'bin', install / 'modules', self.work, self.other):
            folder.mkdir(parents=True)
        (install / 'modules' / 'm.txt').write_text('module\n')
        (self.other / 'o.txt').write_text('other\n')
        compiler = install / 'bin' / 'c'
        compiler.write_text('#!/bin/sh\ncat "$@" && echo made > made.txt\n')
        compiler.chmod(0o755)
        self.launcher = self.root / 'launcher'
        source = Path(__file__).parent.parent / 'lockdown' / 'launcher.c'
        subprocess.run(['cc', '-O2', f'-DFOLDER="{install}"', f'-DBINARY="{compiler}"', str(source), '-o',
                        str(self.launcher)], check=True)

    def run_launcher(self, *arguments: str) -> subprocess.CompletedProcess:
        return subprocess.run([str(self.launcher), *arguments], cwd=self.work, capture_output=True, text=True)

    def test_the_compiler_reads_its_install_and_writes_the_work_folder(self):
        done = self.run_launcher(f'--write={self.work}', '--', str(self.root / 'install' / 'modules' / 'm.txt'))
        self.assertEqual((done.returncode, done.stdout), (0, 'module\n'))
        self.assertTrue((self.work / 'made.txt').exists())

    def test_paths_not_given_are_unreadable(self):
        self.assertNotEqual(self.run_launcher(f'--write={self.work}', '--', str(self.other / 'o.txt')).returncode, 0)
        self.assertEqual(self.run_launcher(f'--read={self.other}', f'--write={self.work}', '--',
                                           str(self.other / 'o.txt')).returncode, 0)

    def test_without_write_paths_nothing_is_written(self):
        self.assertNotEqual(self.run_launcher('--', str(self.root / 'install' / 'modules' / 'm.txt')).returncode, 0)
        self.assertFalse((self.work / 'made.txt').exists())

    def test_a_write_path_may_not_overlap_the_install(self):
        done = self.run_launcher(f'--write={self.root}', '--', 'x')
        self.assertIn('overlaps the locked folder', done.stderr)


class EnvironmentTests(unittest.TestCase):
    def test_credentials_stay_outside_the_sandbox(self):
        secrets = {'GITHUB_TOKEN': 'a', 'GH_TOKEN': 'b', 'ACTIONS_RUNTIME_TOKEN': 'c',
                   'ACTIONS_ID_TOKEN_REQUEST_TOKEN': 'd', 'ACTIONS_ID_TOKEN_REQUEST_URL': 'e'}
        with tempfile.TemporaryDirectory() as scratch, mock.patch.dict(os.environ, {**secrets, 'KEEP': '1'}):
            env = environment(Path(scratch))
        self.assertEqual(env['KEEP'], '1')
        for name in secrets:
            self.assertNotIn(name, env)

    def test_caches_live_in_the_scratch_folder(self):
        with tempfile.TemporaryDirectory() as scratch, mock.patch.dict(os.environ, {'XDG_CACHE_HOME': '/elsewhere'}):
            env = environment(Path(scratch))
            self.assertEqual(env['XDG_CACHE_HOME'], str(Path(scratch) / 'cache'))
            self.assertEqual(env['JAIC_CACHE_DIR'], str(Path(scratch) / 'cache'))


@unittest.skipUnless(sys.platform == 'darwin' and not Sandbox.available(), 'needs sandbox-exec')
class SeatbeltTests(unittest.TestCase):
    def run_inside(self, *command: str) -> int:
        with tempfile.TemporaryDirectory() as scratch:
            sandbox = Sandbox(writes=[Path(scratch)])
            return subprocess.run(sandbox.wrap(list(command)), cwd=scratch, env=environment(Path(scratch)),
                                  capture_output=True).returncode

    def test_the_scratch_folder_is_writable(self):
        self.assertEqual(self.run_inside('/usr/bin/touch', 'made-here'), 0)

    def test_the_home_folder_is_neither_readable_nor_writable(self):
        self.assertNotEqual(self.run_inside('/bin/ls', str(Path.home() / 'Library')), 0)
        self.assertNotEqual(self.run_inside('/usr/bin/touch', str(Path.home() / '.bench-sandbox-probe')), 0)

    def test_there_is_no_network(self):
        self.assertNotEqual(self.run_inside('/usr/bin/curl', '-s', '--max-time', '5', 'https://example.com'), 0)


if __name__ == '__main__':
    unittest.main()
