import re
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import stdlib_fuzz as sf
class SignatureTests(unittest.TestCase):
    def test_runtime_error_keeps_file_line_and_message(self):
        err = 'x/stdlib/String/bytes.jai:6:5: error: runtime error: assertion failed: `a` is false\n  code\n'
        self.assertEqual(sf.signature_of(1, err), 'bytes.jai:6:5: runtime error: assertion failed: `a` is false')

    def test_large_numbers_are_normalised(self):
        err = 'f.jai:2:1: error: runtime error: cast of 8195237237126968761 to `u8` overflows\n'
        self.assertIn('cast of N to', sf.signature_of(1, err))

    def test_timeout_and_signals(self):
        self.assertEqual(sf.signature_of(None, ''), 'timeout')
        self.assertEqual(sf.signature_of(-11, ''), 'exit -11')

    def test_last_case(self):
        out = 'CASE A.f 1 256\nCASE A.f 2 256\n'
        self.assertEqual(sf.last_case(out), ('A.f', 2, 256))
        self.assertIsNone(sf.last_case(''))

    def test_known_matches_by_short_name(self):
        settings = {'known': {'slice': ['index >= 0']}}
        self.assertTrue(sf.is_known(settings, 'String.slice', 'x: assertion failed: `index >= 0`'))
        self.assertFalse(sf.is_known(settings, 'String.split', 'x: assertion failed: `index >= 0`'))


class EngineTests(unittest.TestCase):
    def test_a_module_without_fuzzable_procedures_is_not_run_under_the_engine(self):
        import argparse
        import types
        runner = types.SimpleNamespace(
            args=argparse.Namespace(only='', corpus='c', artifacts='a'),
            config={},
            build=lambda module, settings: (Path('harness.jai'), [], ['x takes a pointer']),
        )
        built = []
        original = sf.build_engine
        sf.build_engine = lambda *a: built.append(a)
        try:
            report = sf.engine_module(runner, 'Xar')
        finally:
            sf.build_engine = original
        self.assertEqual(built, [])
        self.assertEqual((report.error, report.findings), ('', []))
        self.assertEqual(report.skipped, ['x takes a pointer'])


class OwnHomeTests(unittest.TestCase):
    def test_a_module_is_given_user_folders_of_its_own_that_are_removed_after(self):
        import tempfile
        import types
        with tempfile.TemporaryDirectory() as scratch:
            runner = types.SimpleNamespace(scratch=Path(scratch), env=None)
            with sf.own_home(runner, 'Extensions/Storage'):
                home = Path(runner.env['HOME'])
                self.assertEqual(Path(runner.env['XDG_CONFIG_HOME']).parent, home)
                self.assertEqual(Path(runner.env['APPDATA']).parent, home)
                self.assertEqual(home.parent, Path(scratch))
                (home / 'config').mkdir()
            self.assertIsNone(runner.env)
            self.assertFalse(home.exists())


class EngineRoundsTests(unittest.TestCase):
    def test_a_crash_ends_one_round_and_the_next_round_gets_the_time_left(self):
        import tempfile
        with tempfile.TemporaryDirectory() as tmp:
            artifacts = Path(tmp)
            seen = []

            def run(remaining):
                seen.append(remaining)
                if len(seen) == 1:
                    (artifacts / 'crash-1').write_text('x', encoding='utf-8')
                return f'round {len(seen)}'

            now = iter([0.0, 0.0, 10.0])
            rounds = sf.engine_rounds(run, artifacts, 60, clock=lambda: next(now))
        self.assertEqual(seen, [60, 50])
        self.assertEqual([(log, [p.name for p in found]) for log, found in rounds],
                         [('round 1', ['crash-1']), ('round 2', [])])

    def test_the_rounds_stop_when_the_time_is_used(self):
        import tempfile
        with tempfile.TemporaryDirectory() as tmp:
            artifacts = Path(tmp)

            def run(remaining):
                (artifacts / f'crash-{remaining}').write_text('x', encoding='utf-8')
                return ''

            now = iter([0.0, 0.0, 59.5])
            rounds = sf.engine_rounds(run, artifacts, 60, clock=lambda: next(now))
        self.assertEqual(len(rounds), 1)


class ReplayTests(unittest.TestCase):
    def test_a_replay_that_hangs_reports_no_exit_code(self):
        code, _, err = sf.replay_artifact(['sh', '-c', 'echo CASE A.f; exec sleep 5'], {}, Path('.'), 0.3)
        self.assertIsNone(code)
        self.assertEqual(sf.signature_of(code, err), 'timeout')

    def test_a_replay_that_ends_reports_its_output(self):
        done = sf.replay_artifact(['sh', '-c', 'echo out; echo err >&2; exit 3'], {}, Path('.'), 5)
        self.assertEqual(done, (3, 'out\n', 'err\n'))


class SandboxTests(unittest.TestCase):
    def arguments(self, scratch, **given):
        import argparse
        return argparse.Namespace(jaic='jaic', stdlib='stdlib', scratch=scratch, corpus=f'{scratch}/corpus',
                                  artifacts=f'{scratch}/artifacts', **given)

    def test_a_missing_sandbox_stops_the_run_with_the_install_command(self):
        with tempfile.TemporaryDirectory() as scratch, mock.patch.object(sf.Sandbox, 'available', return_value='bwrap (bubblewrap) is not installed'):
            with self.assertRaisesRegex(SystemExit, 'bwrap .* is not installed.*apt-get install bubblewrap.*--no-sandbox'):
                sf.Runner(self.arguments(scratch, no_sandbox=False))

    def test_the_folders_a_sandboxed_run_writes_exist_before_it_starts(self):
        with tempfile.TemporaryDirectory() as scratch, mock.patch.object(sf.Sandbox, 'available', return_value=''):
            sf.Runner(self.arguments(scratch, no_sandbox=False))
            self.assertTrue(Path(scratch, 'corpus').is_dir())
            self.assertTrue(Path(scratch, 'artifacts').is_dir())


class EngineLogTests(unittest.TestCase):
    def test_a_noisy_engine_keeps_only_the_end_of_its_log(self):
        noisy = 'import sys\nfor _ in range(200): sys.stderr.write("x" * 99_999 + "\\n")\nprint("out")\nsys.stderr.write("SUMMARY: end\\n")'
        log = sf.engine_log([sys.executable, '-c', noisy], None, Path('.'), limit=1 << 20)
        self.assertTrue(log.endswith('SUMMARY: end\n'))
        self.assertLessEqual(len(log), 1 << 20)

    def test_the_lines_that_report_a_stop_are_kept(self):
        log = 'INFO: x\n==1== ERROR: libFuzzer: deadly signal\n#5: cov: 1 ft: 2 corp: 3\nSUMMARY: libFuzzer: deadly signal\n'
        self.assertEqual(sf.engine_errors(log), ['==1== ERROR: libFuzzer: deadly signal', 'SUMMARY: libFuzzer: deadly signal'])
        self.assertEqual(sf.engine_errors('#1: cov: 1\n'), [])

    def test_the_frames_of_a_sanitizer_report_are_kept(self):
        log = '==1==ERROR: AddressSanitizer: SEGV on unknown address 0x0\n    #0 0x55 in fuzzer::GlobalEnv::RunOneMergeJob(fuzzer::FuzzJob*) f.cpp:1\n    #1 0x56 in main\nnoise\n'
        self.assertEqual(len(sf.engine_errors(log)), 3)

    def test_a_memory_profile_keeps_its_sizes_and_every_stack(self):
        total = 'Live Heap Allocations: 1600 bytes in 9 chunks; quarantined: 2 bytes in 1 chunks; showing top 95%'
        stacks = []
        for i in range(8):
            stacks.append(f'{800 - i} byte(s) ({50 - i}%) in {i + 1} allocation(s)')
            stacks += [f'    #{n} 0x55 in frame_{i}_{n} a.jai:1' for n in range(12)]
        log = '\n'.join(['==1== ERROR: libFuzzer: out-of-memory (used: 2100Mb; limit: 2048Mb)', total, *stacks,
                         'SUMMARY: libFuzzer: out-of-memory'])
        self.assertEqual(sf.engine_errors(log), log.splitlines())


class TargetsTests(unittest.TestCase):
    def test_every_module_is_fuzzed_unless_skipped(self):
        modules = sf.discover_modules()
        for expected in ('String', 'Extensions/Json', 'Extensions/Protobuf/Schema'):
            self.assertIn(expected, modules)
        self.assertFalse([m for m in modules if m.split('/')[-1] in ('tests', 'benches')])
        fuzzed = sf.fuzzed_modules({'String': {'skip': 'why'}, 'internal/*': {'skip': 'private'}})
        self.assertNotIn('String', fuzzed)
        self.assertFalse([m for m in fuzzed if m.startswith('internal/')])
        self.assertIn('Unicode', fuzzed)

    def test_a_module_for_another_system_is_not_fuzzed(self):
        """The nightly runs on Linux, so a module that asserts another OS would only fail to build there."""
        for module in sf.fuzzed_modules(sf.load_config()):
            source = (sf.ROOT / 'stdlib' / module / 'module.jai').read_text(encoding='utf-8')
            asserted = re.findall(r'^#assert\(?\s*OS == \.(\w+)\s*[,;)]', source, re.M)
            self.assertIn(asserted[:1], ([], ['LINUX']), module)

    def test_exact_entry_beats_glob(self):
        config = {'internal/*': {'skip': 'private'}, 'internal/hash': {'deny': {}}}
        self.assertEqual(sf.skip_reason(config, 'internal/hash'), '')
        self.assertEqual(sf.skip_reason(config, 'internal/bits'), 'private')
        self.assertEqual(sf.settings_for(config, 'Math'), {})

    def test_matrix_covers_each_fuzzed_module_once(self):
        config = {'internal/*': {'skip': 'private'}}
        groups = sf.matrix(config, per_job=7)['include']
        listed = [m for g in groups for m in g['modules'].split()]
        self.assertEqual(listed, sf.fuzzed_modules(config))
        self.assertTrue(all(len(g['modules'].split()) <= 7 for g in groups))

    def test_checker_finds_empty_reasons_and_unknown_names(self):
        import check_targets as ct
        modules = ['String', 'Base64']
        bad = ct.problems({'String': {'deny': {'slice': ' '}}, 'Nope': {'skip': 'x'}, 'Base64': {'skip': ''}, 'internal/*': {'skip': 'x'}}, modules)
        text = '\n'.join(bad)
        self.assertIn('String.slice: deny needs a reason', text)
        self.assertIn('Nope: names no module', text)
        self.assertIn('Base64: skip needs a reason', text)
        self.assertIn('internal/*: names no module', text)
        self.assertEqual(ct.problems({'String': {'deny': {'slice': 'asserts'}}}, modules), [])

    def test_a_repeated_key_is_an_error_not_the_last_one_winning(self):
        with self.assertRaisesRegex(ValueError, 'get'):
            sf.parse_config('{"Json": {"deny": {"get": "a", "get": "b"}}}')
        self.assertEqual(sf.parse_config('{"Json": {"deny": {"get": "a"}}}'), {'Json': {'deny': {'get': 'a'}}})

    def test_the_checked_in_targets_pass_the_checker(self):
        import check_targets as ct
        self.assertEqual(ct.problems(sf.load_config(), sf.discover_modules()), [])


if __name__ == '__main__':
    unittest.main()
