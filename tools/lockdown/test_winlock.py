"""Tests for the Windows lockdown: the text and commands `winlock.py` builds run anywhere; the launcher and
broker round trip runs on Windows with the Visual Studio C++ tools, as you, with no elevation (the broker's
console mode stands in for the service, so the account is you and the check that the account alone can
read the folder needs a real `lock`; see docs/tools/lockdown.md).

    python tools/run_tests.py -p tools/lockdown/test_winlock.py
"""
from __future__ import annotations

import os
import shutil
import subprocess
import sys
import tempfile
import unittest
import uuid
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import winlock  # noqa: E402

WINDOWS = sys.platform == 'win32'
CMD = Path(os.environ.get('SystemRoot', r'C:\Windows')) / 'System32' / 'cmd.exe'


class BuilderTests(unittest.TestCase):
    def test_the_config_lists_the_binaries_and_containers(self):
        text = winlock.config_text('S-1-5-21-1', Path(r'C:\tool'), '_tool', {'tool.exe': Path(r'C:\tool\bin\tool.exe')},
                                   Path(r'C:\ProgramData\lockdown\_tool\grants.txt'))
        self.assertEqual(text.splitlines(), [
            'user=S-1-5-21-1', r'folder=C:\tool', 'container=lockdown._tool', 'container.loopback=lockdown._tool.lo',
            r'grants=C:\ProgramData\lockdown\_tool\grants.txt', 'binary=tool.exe\tC:\\tool\\bin\\tool.exe'])

    def test_locking_makes_the_service_the_owner_and_lists_only_it_system_and_the_containers(self):
        commands = winlock.lock_commands(Path(r'C:\tool'), 'S-1-5-80-9', ['S-1-15-2-1', 'S-1-15-2-2'])
        flat = [' '.join(c) for c in commands]
        self.assertIn(r'icacls C:\tool /inheritance:r', flat)
        grant = next(c for c in commands if '/grant:r' in c)
        self.assertEqual(grant[3:], ['*S-1-5-18:(OI)(CI)F', '*S-1-5-80-9:(OI)(CI)F',
                                     '*S-1-15-2-1:(OI)(CI)RX', '*S-1-15-2-2:(OI)(CI)RX'])
        self.assertTrue(any('/setowner' in c and '*S-1-5-80-9' in c for c in commands))
        # What is inside is reset to inherit from the folder before the owner changes.
        reset = next(i for i, c in enumerate(commands) if '/reset' in c)
        owner = next(i for i, c in enumerate(commands) if '/setowner' in c)
        self.assertLess(reset, owner)

    def test_unlocking_returns_the_folder_to_the_user(self):
        commands = winlock.unlock_commands(Path(r'C:\tool'), 'S-1-5-21-1')
        self.assertEqual(commands[0][0], 'takeown')
        self.assertIn('/reset', commands[1])
        self.assertEqual(commands[2], ['icacls', r'C:\tool', '/setowner', '*S-1-5-21-1', '/T', '/C', '/Q'])

    def test_the_service_runs_as_its_own_virtual_account(self):
        command = winlock.service_command('_tool', Path(r'C:\Program Files\lockdown\_tool'))
        self.assertEqual(command[:3], ['sc.exe', 'create', 'lockdown-_tool'])
        self.assertEqual(command[command.index('obj=') + 1], r'NT SERVICE\lockdown-_tool')
        self.assertEqual(command[command.index('binPath=') + 1],
                         r'"C:\Program Files\lockdown\_tool\broker.exe" --service _tool "C:\Program Files\lockdown\_tool\config.txt"')

    def test_only_a_program_in_a_launchers_folder_under_the_root_is_installed(self):
        root = Path(r'C:\Program Files\lockdown')
        self.assertTrue(winlock.is_installed_launcher(root / '_tool' / 'launchers' / 'tool.exe', root))
        self.assertFalse(winlock.is_installed_launcher(root / '_tool' / 'broker.exe', root))
        self.assertFalse(winlock.is_installed_launcher(root / '_tool' / 'launchers' / 'a.dll', root))
        self.assertFalse(winlock.is_installed_launcher(Path(r'C:\Users\x\launchers\tool.exe'), root))


@unittest.skipUnless(WINDOWS, 'Windows only')
class RoundTripTests(unittest.TestCase):
    """A launcher and a broker in console mode, running `cmd.exe` in an AppContainer."""

    @classmethod
    def setUpClass(cls):
        try:
            cls.helpers = Path(tempfile.mkdtemp(prefix='lockdown-helpers-'))
            cls.broker, cls.launcher = winlock.build_helpers(cls.helpers)
        except SystemExit as error:
            raise unittest.SkipTest(str(error))

    @classmethod
    def tearDownClass(cls):
        shutil.rmtree(cls.helpers, ignore_errors=True)

    def setUp(self):
        self.base = Path(tempfile.mkdtemp(prefix='lockdown-test-')).resolve()
        self.account = '_t' + uuid.uuid4().hex[:8]
        self.folder = self.base / 'locked'
        self.folder.mkdir()
        (self.folder / 'secret.txt').write_text('the secret')
        (self.base / 'other.txt').write_text('not the secret')
        launchers = self.base / 'root' / self.account / 'launchers'
        launchers.mkdir(parents=True)
        self.launcher_path = launchers / 'cmd.exe'
        shutil.copyfile(self.launcher, self.launcher_path)
        plain, loopback = winlock.container_names(self.account)
        self.sids = [winlock.container_sid(plain), winlock.container_sid(loopback)]
        # The locked folder lists the containers, as `lock` does (the account is us here).
        for sid in self.sids:
            subprocess.run(['icacls', str(self.folder), '/grant', f'*{sid}:(OI)(CI)RX'], check=True, capture_output=True)
        config = self.base / 'config.txt'
        config.write_text(winlock.config_text(winlock.user_sid(), self.folder, self.account, {'cmd.exe': CMD},
                                              self.base / 'grants.txt'), encoding='utf-8', newline='\n')
        self.process = subprocess.Popen([str(self.broker), '--console', self.account, str(config)],
                                        stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        self.assertEqual(self.process.stdout.readline().strip(), 'ready', self.process.poll())

    def tearDown(self):
        self.process.kill()
        self.process.wait()
        self.process.stdout.close()
        self.process.stderr.close()
        import ctypes
        for name in winlock.container_names(self.account):
            ctypes.WinDLL('userenv').DeleteAppContainerProfile(name)
        shutil.rmtree(self.base, ignore_errors=True)

    def launch(self, *arguments: str, cwd: Path | None = None) -> subprocess.CompletedProcess:
        return subprocess.run([str(self.launcher_path), *arguments], capture_output=True, text=True,
                              cwd=cwd or CMD.parents[1], timeout=60)

    def test_output_error_and_exit_code_come_back(self):
        done = self.launch('--', '/c', 'echo', 'hello')
        self.assertEqual((done.returncode, done.stdout.strip()), (0, 'hello'), done.stderr)
        self.assertEqual(self.launch('--', '/c', 'exit', '7').returncode, 7)
        done = self.launch('--', '/c', 'echo', 'oops', '1>&2')
        self.assertEqual((done.returncode, done.stderr.strip()), (0, 'oops'), done.stdout)

    def test_arguments_with_spaces_arrive_whole(self):
        done = self.launch('--', '/c', 'echo', 'a b  c')
        self.assertIn('a b  c', done.stdout)

    def test_the_binary_reads_the_locked_folder_and_the_read_paths_only(self):
        # `more <` opens the file itself; `type` lists its folder first, which a file grant does not allow.
        secret, other = str(self.folder / 'secret.txt'), str(self.base / 'other.txt')
        self.assertEqual(self.launch('--', '/c', 'more', '<', secret).stdout.strip(), 'the secret')
        self.assertNotEqual(self.launch('--', '/c', 'more', '<', other).returncode, 0)
        done = self.launch(f'--read={other}', '--', '/c', 'more', '<', other)
        self.assertEqual(done.stdout.strip(), 'not the secret', done.stderr)

    def test_the_binary_writes_only_to_the_write_paths(self):
        outside = self.base / 'outside'
        outside.mkdir()
        self.assertNotEqual(self.launch('--', '/c', 'echo', 'x', '>', str(outside / 'a.txt')).returncode, 0)
        self.assertFalse((outside / 'a.txt').exists())

        inside = self.base / 'inside'
        inside.mkdir()
        done = self.launch(f'--write={inside}', '--', '/c', 'echo', 'x', '>', str(inside / 'a.txt'))
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual((inside / 'a.txt').read_text().strip(), 'x')
        # What the binary made can be removed by us.
        (inside / 'a.txt').unlink()

    def test_a_write_path_may_not_overlap_the_locked_folder(self):
        for path in (self.folder, self.folder / 'sub', self.base):
            (self.folder / 'sub').mkdir(exist_ok=True)
            done = self.launch(f'--write={path}', '--', '/c', 'echo', 'x')
            self.assertEqual(done.returncode, 70, path)
            self.assertIn('overlaps the locked folder', done.stderr)

    def test_the_binary_has_no_network(self):
        done = self.launch('--', '/c', 'ping', '-n', '1', '127.0.0.1')
        self.assertNotEqual(done.returncode, 0, done.stdout)

    def test_a_launcher_for_an_unknown_binary_is_refused(self):
        other = self.launcher_path.with_name('powershell.exe')
        shutil.copyfile(self.launcher, other)
        done = subprocess.run([str(other), '--', '-c', 'echo'], capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 70)
        self.assertIn('no binary', done.stderr)

    def test_a_missing_broker_is_reported(self):
        self.process.kill()
        self.process.wait()
        done = self.launch('--', '/c', 'echo', 'hello')
        self.assertEqual(done.returncode, 70)
        self.assertIn('cannot reach the broker', done.stderr)

    def test_killing_the_launcher_ends_the_binary(self):
        marker = self.base / 'marker'
        marker.mkdir()
        child = subprocess.Popen([str(self.launcher_path), f'--write={marker}', '--', '/c', 'ping', '-n', '30', '127.0.0.1', '>', 'nul'],
                                 cwd=self.base)
        child.kill()
        child.wait()
        # The broker ends the job; a following run still works.
        self.assertEqual(self.launch('--', '/c', 'echo', 'again').stdout.strip(), 'again')


if __name__ == '__main__':
    unittest.main()
