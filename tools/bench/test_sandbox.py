

import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from unittest import mock

from bench.sandbox import Sandbox, environment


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


class AvailabilityScript(unittest.TestCase):
    def test_the_script_says_whether_this_machine_can_sandbox(self):
        script = Path(__file__).with_name('sandbox.py')
        with tempfile.TemporaryDirectory() as elsewhere:
            said = subprocess.run([sys.executable, str(script)], cwd=elsewhere, text=True, capture_output=True, check=True, encoding="utf-8").stdout.strip()
        self.assertEqual(said, Sandbox.available() or 'available')


if __name__ == '__main__':
    unittest.main()
