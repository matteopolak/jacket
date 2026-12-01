"""Argument handling of the `just lockdown`, `just locked` and `just compare` recipes (workflow.py)."""
from __future__ import annotations

import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import workflow  # noqa: E402


class LockdownCommandTests(unittest.TestCase):
    def test_setup_runs_lock_through_sudo(self):
        command = workflow.lockdown_command('setup', '/x/folder', 'tools', '_acct', True, platform='darwin', is_root=False)
        self.assertEqual(command[0], 'sudo')
        self.assertEqual(command[2:], [str(workflow.HERE / 'lockdown.py'), 'lock', '/x/folder', '--bin', 'tools', '--move',
                                       '--account', '_acct'])

    def test_root_and_windows_skip_sudo(self):
        self.assertNotEqual(workflow.lockdown_command('setup', '/x', None, None, False, platform='linux', is_root=True)[0], 'sudo')
        self.assertNotEqual(workflow.lockdown_command('unlock', '/x', None, None, False, platform='win32')[0], 'sudo')

    def test_status_needs_no_folder_or_root(self):
        command = workflow.lockdown_command('status', None, None, None, False, platform='darwin', is_root=False)
        self.assertEqual(command[-1], 'status')
        self.assertNotEqual(command[0], 'sudo')

    def test_unlock_needs_a_folder(self):
        with self.assertRaises(SystemExit):
            workflow.lockdown_command('unlock', '', None, None, False, platform='darwin', is_root=True)

    def test_unlock_ignores_setup_flags(self):
        command = workflow.lockdown_command('unlock', '/x', 'bin', None, True, platform='darwin', is_root=True)
        self.assertEqual(command[-2:], ['unlock', '/x'])


class LockedCompilerTests(unittest.TestCase):
    def test_environment_wins(self):
        self.assertEqual(workflow.locked_compiler({'LOCKED_COMPILER': '/c/tool'}, {}), Path('/c/tool'))

    def test_first_launcher_of_the_only_account(self):
        found = {'_a': [Path('/l/_a/alpha'), Path('/l/_a/beta')]}
        self.assertEqual(workflow.locked_compiler({}, found), Path('/l/_a/alpha'))

    def test_nothing_locked_or_several_folders_fail(self):
        with self.assertRaises(SystemExit):
            workflow.locked_compiler({}, {})
        with self.assertRaises(SystemExit):
            workflow.locked_compiler({}, {'_a': [Path('/a')], '_b': [Path('/b')]})

    def test_launchers_by_platform(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / '_a').mkdir()
            (root / '_a' / 'tool').write_text('')
            (root / '_w' / 'launchers').mkdir(parents=True)
            (root / '_w' / 'launchers' / 'tool.exe').write_text('')
            (root / '_w' / 'launchers' / 'notes.txt').write_text('')
            self.assertEqual(workflow.launchers('darwin', unix_root=root), {'_a': [root / '_a' / 'tool']})
            self.assertEqual(workflow.launchers('win32', windows_root=root), {'_w': [root / '_w' / 'launchers' / 'tool.exe']})


class RunAndCompareTests(unittest.TestCase):
    def test_run_parser_keeps_program_arguments(self):
        args = workflow.build_parser().parse_args(['run', 'f.jai', '--read', '/a,/b', '--', '-v', 'x'])
        self.assertEqual(args.file, Path('f.jai'))
        self.assertEqual([p.name for p in workflow.split_reads(args.read)], ['a', 'b'])
        self.assertEqual(args.rest, ['-v', 'x'])
        args = workflow.build_parser().parse_args(['run', 'f.jai', '--', '-x', '--', 'y'])
        self.assertEqual(args.rest, ['-x', '--', 'y'])

    def test_compare_arguments(self):
        with tempfile.TemporaryDirectory() as temp:
            expected = Path(temp) / 'expected.json'
            argv = workflow.compare_arguments(['grid', 'f.jai'], Path('/l/a'), Path('/t/jaic'), Path('/o'), 'run', 4, 60,
                                              expected)
            self.assertNotIn('--expected', argv)
            expected.write_text('[]')
            argv = workflow.compare_arguments(['grid'], Path('/l/a'), Path('/t/jaic'), Path('/o'), 'check', 4, 60, expected)
            self.assertEqual(argv[:4], ['--a', '/l/a', '--b', '/t/jaic'])
            self.assertIn('--sandbox', argv)
            self.assertEqual(argv[argv.index('--expected') + 1], str(expected))
            self.assertEqual(argv[-1], 'grid')

    def test_outcome_diff(self):
        differs = {'name': 'file_x', 'verdict': 'output_differs',
                   'a': {'status': 'runtime', 'exit': 1, 'error': 'Assertion failed!', 'stdout': 'one\n', 'stderr': ''},
                   'b': {'status': 'ok', 'exit': 0, 'error': '', 'stdout': 'one\nok\n', 'stderr': ''}}
        same = {'name': 'file_y', 'verdict': 'same',
                'a': {'status': 'ok', 'exit': 0, 'error': '', 'stdout': 'hi\n'},
                'b': {'status': 'ok', 'exit': 0, 'error': '', 'stdout': 'hi\n'}}
        with tempfile.TemporaryDirectory() as temp:
            results = Path(temp) / 'results.json'
            results.write_text(json.dumps({'records': [differs, same]}))
            plain = workflow.outcome_diff(results, colour=False).splitlines()
            coloured = workflow.outcome_diff(results, colour=True)
        self.assertEqual(plain[0], '== file_x: output_differs')
        self.assertEqual(plain[1:4], ['--- A', '+++ B', '@@ -1,3 +1,3 @@'])
        for line in (' one', '+ok', '-Assertion failed!', '-exit status 1', '+exit status 0'):
            self.assertIn(line, plain)
        self.assertEqual(plain[-2:], ['== file_y: same', 'A and B match'])
        self.assertIn('\x1b[31m-exit status 1\x1b[0m', coloured)
        self.assertIn('\x1b[32m+ok\x1b[0m', coloured)


if __name__ == '__main__':
    unittest.main()
