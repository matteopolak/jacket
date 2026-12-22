import contextlib
import doctest
import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from bench import wiki, wiki_backends, wiki_host, wiki_page, wiki_record, wiki_release, wiki_set
from bench.results import Report, Result
from bench.stats import Stat
from toolkit.repo import ROOT


def stat(value: float, low: float | None = None, high: float | None = None) -> dict:
    return {'n': 5, 'median': value, 'min': low if low is not None else value,
            'max': high if high is not None else value, 'mad': 0.0}


def fake_result(platform: str, scale: float = 1.0, host: dict | None = None) -> dict:
    ok = {'status': 'ok', 'wall': stat(0.45 * scale, 0.44 * scale, 0.5 * scale), 'cpu': stat(0.9 * scale),
          'rss_mib': stat(220.0), 'stages': {'front end': stat(0.2 * scale), 'compile-time execution': stat(0.01),
                                              'codegen': stat(0.15 * scale), 'link': stat(0.05), 'other': stat(0.04)},
          'source': {'files': 1, 'lines': 2000, 'procs': 150, 'structs': 20, 'bytes': 60000},
          'lines_per_second': {'front end': 10000.0 / scale, 'codegen': 13333.3, 'total': 4444.4 / scale},
          'executable_bytes': 900000, 'ir_instructions': 52000}
    check = {**{k: v for k, v in ok.items() if k != 'executable_bytes'}, 'backend': None}
    run = {'status': 'ok', 'wall': stat(1.5 * scale), 'cpu': stat(1.4 * scale), 'rss_mib': stat(1.8),
           'stages': {}, 'source': {'lines': 77, 'procs': 5, 'structs': 1}, 'executable_bytes': 300000}
    return {'format': wiki_record.FORMAT, 'platform': platform, 'date': '2026-12-07T10:00:00+00:00',
            'jaic': {'release': 'v0.45.0', 'version': 'jaic 0.45.0'},
            'host': host if host is not None else {'os': 'macOS', 'os_version': '15.1', 'arch': 'arm64',
                                                   'cpu': 'Apple M2', 'cores': 8, 'threads': 8, 'ram_gib': 16.0,
                                                   'disk': 'NVMe'},
            'settings': {'repeat': 5, 'warmup': 1},
            'results': {'hello/check': {**check, 'wall': stat(0.012 * scale),
                                        'source': {'lines': 3, 'procs': 1, 'structs': 0}},
                        'focus/check': check,
                        'focus/build/llvm': {**ok, 'backend': 'llvm'},
                        'focus/build/cranelift': {**ok, 'backend': 'cranelift', 'wall': stat(0.3 * scale),
                                                  'stages': {'front end': stat(0.2)}},
                        'ray-tracer/run-build/llvm': {**run, 'backend': 'llvm'},
                        'ray-tracer/run-build/cranelift': {**run, 'backend': 'cranelift', 'wall': stat(1.2 * scale)},
                        'jails/build/cranelift': {'status': 'failed', 'reason': 'link failed', 'backend': 'cranelift'}}}


def write_wiki(folder: Path, results: dict[str, dict]) -> None:
    (folder / 'benchmarks').mkdir(parents=True, exist_ok=True)
    for platform, data in results.items():
        (folder / 'benchmarks' / f'{platform}.json').write_text(json.dumps(data), encoding='utf-8')


class UnitTests(unittest.TestCase):
    def test_seconds(self):
        self.assertEqual([wiki_page.seconds(v) for v in (0.0000004, 0.0123, 0.45, 2.414, 31.5, 125, None)],
                         ['0 us', '12.3 ms', '450 ms', '2.41 s', '31.5 s', '125 s', '-'])

    def test_memory_sizes_and_counts(self):
        self.assertEqual(wiki_page.mebibytes(1280), '1.25 GiB')
        self.assertEqual(wiki_page.size(4_400_000), '4.2 MiB')
        self.assertEqual(wiki_page.count(1_234_567), '1.2M')
        self.assertEqual(wiki_page.count(None), '-')

    def test_doctests(self):
        for module in (wiki_page, wiki_host, wiki_record, wiki_release, wiki_set, wiki_backends):
            failures, _ = doctest.testmod(module)
            self.assertEqual(failures, 0, module.__name__)

    def test_rates(self):
        self.assertEqual(wiki_record.rates(0, {'front end': 1.0}, 1.0), {})
        self.assertEqual(wiki_record.rates(100, {'front end': 0.0}, 0.5), {'total': 200.0})

    def test_host_probe_gives_every_field(self):
        host = wiki_host.probe(Path(tempfile.gettempdir()))
        self.assertEqual(list(host), list(wiki_host.HOST_FIELDS))
        self.assertTrue(host['arch'])

    def test_parsers_return_none_for_what_they_cannot_read(self):
        self.assertIsNone(wiki_host.physical_cores('processor : 0\n'))
        self.assertIsNone(wiki_host.mem_total_bytes(''))
        self.assertIsNone(wiki_host.cpu_model(''))
        self.assertEqual(wiki_host.parse_windows('not json'), {'os': 'Windows'})
        self.assertIsNone(wiki_host.parse_windows('{"media": "Unspecified"}')['disk'])


class RenderTests(unittest.TestCase):
    files = {'macos-arm64': fake_result('macos-arm64'), 'linux-x64': fake_result('linux-x64', 2.0, {
        'os': 'Ubuntu', 'os_version': '24.04', 'arch': 'x64', 'cpu': None, 'cores': None, 'threads': 16,
        'ram_gib': 32.0, 'disk': None})}

    def test_page_has_a_column_per_platform_and_a_table_per_statistic(self):
        page = wiki_page.render(self.files)
        self.assertIn('|  | linux-x64 | macos-arm64 |', page)
        self.assertIn('| jaic | v0.45.0 | v0.45.0 |', page)
        for title in ('Wall time', 'CPU time', 'Peak memory', 'Front end', 'Code generation', 'Link',
                      'Source lines per second', 'Executable size', 'Run time'):
            self.assertIn(f'\n### {title}\n', page)
        self.assertIn('| Program | Mode | Backend | linux-x64 | macos-arm64 |', page)
        self.assertNotIn('### Other', page)
        self.assertNotIn('## linux-x64', page)

    def test_a_commit_build_shows_main_at_the_short_commit_linked_to_it(self):
        sha = '0123456789abcdef0123456789abcdef01234567'
        files = {**self.files, 'linux-x64': {**fake_result('linux-x64'), 'jaic': {'commit': sha, 'version': 'jaic 0.3.1'}}}
        page = wiki_page.render(files)
        self.assertIn(f'| jaic | [main@012345678](https://github.com/matteopolak/jacket/commit/{sha}) | v0.45.0 |', page)

    def test_every_row_names_its_backend_and_a_check_has_none(self):
        page = wiki_page.render(self.files)
        self.assertIn('| `focus` | check | none | 900 ms | **450 ms** |', page)
        self.assertIn('| `focus` | build | llvm | 900 ms | **450 ms** |', page)
        self.assertIn('| `focus` | build | cranelift | 600 ms | **300 ms** |', page)

    def test_the_best_value_of_a_row_is_bold(self):
        page = wiki_page.render(self.files)
        # Lowest wins for times, memory and sizes: macos-arm64 is the faster platform.
        self.assertIn('| `focus` | build | llvm | 900 ms | **450 ms** |', page)
        # Equal values are all best.
        self.assertIn('| `focus` | build | llvm | **220 MiB** | **220 MiB** |', page)
        self.assertIn('| `focus` | build | llvm | **879 KiB** | **879 KiB** |', page)
        # Highest wins for throughput.
        self.assertIn('| `focus` | build | llvm | 2.2k | **4.4k** |', page)
        self.assertNotIn('| `focus` | build | llvm | **2.2k**', page)

    def test_nothing_is_bold_when_one_platform_has_the_row(self):
        page = wiki_page.render({'macos-arm64': self.files['macos-arm64']})
        self.assertIn('| `focus` | build | llvm | 450 ms |', page)
        self.assertNotIn('**', page)

    def test_run_rows_have_their_own_tables_and_show_the_build_they_run(self):
        page = wiki_page.render(self.files)
        running = page[page.index('## Running'):]
        self.assertIn('| `ray-tracer` | build | llvm | 3.00 s | **1.50 s** |', running)
        self.assertIn('| `ray-tracer` | build | cranelift | 2.40 s | **1.20 s** |', running)
        self.assertNotIn('`focus`', running)
        self.assertNotIn('`ray-tracer`', page[page.index('## Compiling'):page.index('## Running')])

    def test_order_follows_the_benchmark_set_and_the_backend_order(self):
        page = wiki_page.render(self.files)
        wall = page[page.index('### Wall time'):page.index('### CPU time')]
        self.assertLess(wall.index('`hello`'), wall.index('`focus`'))
        self.assertLess(wall.index('| build | llvm |'), wall.index('| build | cranelift |'))

    def test_the_programs_table_names_sources_and_sizes(self):
        page = wiki_page.render(self.files)
        self.assertIn('| `hello` | start-up | one print statement', page)
        self.assertIn('| [4iwen/raytracing](', page)
        self.assertIn('/4iwen/raytracing) | 77 | 5 | 1 |', page)

    def test_render_is_deterministic(self):
        self.assertEqual(wiki_page.render(self.files), wiki_page.render(dict(reversed(self.files.items()))))

    def test_missing_values_show_as_dashes_and_failures_say_so(self):
        page = wiki_page.render(self.files)
        self.assertIn('| CPU | - | Apple M2 |', page)
        self.assertIn('| Cores / threads | 16 | 8 / 8 |', page)
        self.assertIn('| Disk | - | NVMe |', page)
        # `focus/build/cranelift` was recorded with a front end stage only, so it has no code generation row.
        self.assertNotIn('| `focus` | build | cranelift |', page[page.index('### Code generation'):page.index('### Link')])
        self.assertIn('## Not recorded\n\n- linux-x64, `jails/build/cranelift`: failed, link failed\n'
                      '- macos-arm64, `jails/build/cranelift`: failed, link failed\n', page)

    def test_the_page_has_no_notes_to_editors_and_no_paths(self):
        page = wiki_page.render(self.files)
        for text in ('do not edit', 'Do not edit', 'generated', 'tools/bench', '/Users/', 'wiki.py'):
            self.assertNotIn(text, page)

    def test_a_platform_without_results_or_host(self):
        page = wiki_page.render({'linux-x64': {'platform': 'linux-x64', 'results': {}}})
        self.assertIn('| System | - |', page)
        self.assertIn('No results', wiki_page.render({}))

    def test_write_reads_the_benchmarks_folder(self):
        with tempfile.TemporaryDirectory() as folder:
            write_wiki(Path(folder), self.files)
            page = wiki_page.write(Path(folder))
            self.assertEqual(page.name, 'Benchmarks.md')
            self.assertEqual(page.read_text(encoding='utf-8'), wiki_page.render(self.files))


class SetTests(unittest.TestCase):
    def test_every_program_is_a_workload_with_the_modes_the_set_names(self):
        from bench.workloads import all_workloads
        known = {w.name: w for w in all_workloads()}
        for program in wiki_set.BENCHMARK_SET:
            self.assertIn(program.name, known)
            self.assertTrue({m.value for m in known[program.name].modes} >= set(program.modes), program.name)
            self.assertEqual(known[program.name].runtime, program.group == wiki_set.RUN, program.name)
            self.assertTrue(program.what and not program.what.endswith('.'), program.name)

    def test_programs_with_a_project_come_from_the_corpus_and_the_others_do_not(self):
        from bench.workloads import CorpusProject, all_workloads
        known = {w.name: w for w in all_workloads()}
        for program in wiki_set.BENCHMARK_SET:
            self.assertEqual(isinstance(known[program.name].source, CorpusProject), program.project is not None,
                             program.name)

    def test_there_are_compile_and_run_programs_and_the_start_up_one(self):
        self.assertEqual({p.group for p in wiki_set.BENCHMARK_SET}, set(wiki_set.GROUPS))
        self.assertIn('ray-tracer/run-optimized', wiki_set.KEYS)
        self.assertIn('hello/check', wiki_set.harness_keys())
        self.assertNotIn('ray-tracer/run-optimized', wiki_set.harness_keys())


class BackendTests(unittest.TestCase):
    def test_names_come_from_the_usage_error(self):
        self.assertEqual(wiki_backends.parse_names('error[cli-usage]: `-backend` takes llvm, cranelift or other, not `x`'),
                         ['llvm', 'cranelift', 'other'])
        self.assertEqual(wiki_backends.parse_names('`-backend` takes llvm or cranelift, not `x`'), ['llvm', 'cranelift'])
        self.assertEqual(wiki_backends.parse_names('nothing'), [])

    def fake_jaic(self, folder: Path, names: str, missing: str, no_optimized: str) -> Path:
        """A script that answers like jaic: the usage error for an unknown name, a failure for the name it lacks,
        and for the name that writes no optimized builds a `backend    llvm` row under `-optimized` flags."""
        script = folder / 'jaic'
        script.write_text('#!/bin/sh\n'
                          'for a in "$@"; do [ "$prev" = -backend ] && name=$a; [ "$a" = -o ] && opt=1; prev=$a; done\n'
                          'case "$*" in\n'
                          f"  *no-such-backend*) echo 'error: `-backend` takes {names}, not `x`' >&2; exit 1;;\n"
                          'esac\n'
                          f'[ "$name" = {missing} ] && exit 1\n'
                          f'[ "$name" = {no_optimized} ] && [ -n "$opt" ] && name=llvm\n'
                          'echo "  backend    $name 1.0" >&2\n', encoding='utf-8')
        script.chmod(0o755)
        return script

    @unittest.skipIf(os.name == 'nt', 'the fake compiler is a shell script')
    def test_a_backend_the_release_lacks_or_cannot_use_for_a_mode_is_left_out(self):
        with tempfile.TemporaryDirectory() as folder:
            jaic = self.fake_jaic(Path(folder), 'llvm, cranelift or other', 'other', 'cranelift')
            self.assertEqual(wiki_backends.supported(jaic), {'build': ['llvm', 'cranelift'], 'optimized': ['llvm']})

    @unittest.skipIf(os.name == 'nt', 'the fake compiler is a shell script')
    def test_a_jaic_that_names_no_backends_is_refused(self):
        with tempfile.TemporaryDirectory() as folder:
            script = Path(folder) / 'jaic'
            script.write_text('#!/bin/sh\nexit 0\n', encoding='utf-8')
            script.chmod(0o755)
            with self.assertRaises(ValueError):
                wiki_backends.supported(script)

    def test_the_plan_narrows_to_the_wanted_backends_and_rejects_unknown_ones(self):
        found = {'build': ['llvm', 'cranelift'], 'optimized': ['llvm']}
        with mock.patch.object(wiki_backends, 'supported', return_value=found):
            self.assertEqual(wiki_record.backend_plan(Path('jaic'), 'llvm'), {'build': ['llvm'], 'optimized': ['llvm']})
            self.assertEqual(wiki_record.backend_plan(Path('jaic'), ''), found)
            with self.assertRaisesRegex(ValueError, 'no code generator other'):
                wiki_record.backend_plan(Path('jaic'), 'other')

    def test_passes_check_once_and_build_per_mode_with_the_backends_of_that_mode(self):
        keys = wiki_record.selected('')
        plan = {'build': ['llvm', 'cranelift', 'other'], 'optimized': ['llvm']}
        found = wiki_record.passes(keys, plan)
        self.assertEqual([(name, backends) for name, _mode, _keys, backends in found],
                         [('check', []), ('build', ['llvm', 'cranelift', 'other']), ('optimized', ['llvm'])])
        self.assertTrue(all(key.endswith('/check') for key in found[0][2]))
        self.assertEqual([name for name, *_ in wiki_record.passes(keys, {'build': [], 'optimized': []})], ['check'])


class SandboxTests(unittest.TestCase):
    def args(self, *argv: str):
        import argparse
        parser = argparse.ArgumentParser()
        wiki_record.add_arguments(parser)
        return parser.parse_args(argv)

    def test_corpus_programs_are_refused_without_the_sandbox(self):
        with self.assertRaisesRegex(ValueError, 'untrusted'):
            wiki_record.check_sandbox(wiki_record.selected('focus/check'), no_sandbox=True)
        with self.assertRaisesRegex(ValueError, 'untrusted'):
            wiki_record.check_sandbox(wiki_record.selected(''), no_sandbox=True)

    def test_a_row_of_this_repository_may_run_without_the_sandbox(self):
        wiki_record.check_sandbox(wiki_record.selected('hello'), no_sandbox=True)

    def test_a_machine_that_cannot_sandbox_gets_an_install_hint_not_a_way_around_it(self):
        with mock.patch.object(wiki_record.Sandbox, 'available', return_value='bwrap (bubblewrap) is not installed'):
            with self.assertRaisesRegex(ValueError, 'install it') as caught:
                wiki_record.check_sandbox(wiki_record.selected('ray-tracer'), no_sandbox=False)
        self.assertNotIn('--no-sandbox', str(caught.exception))

    def test_run_with_a_checkout_build_refuses_before_touching_anything(self):
        with mock.patch.object(wiki_record, 'checkout_build') as checkout, mock.patch.object(wiki_release, 'latest') as latest:
            with self.assertRaisesRegex(ValueError, 'untrusted'):
                wiki_record.run(self.args('--no-sandbox', '--jaic', 'target/release/jaic'))
        checkout.assert_not_called()
        latest.assert_not_called()

    def test_jaic_and_release_exclude_each_other(self):
        with self.assertRaises(SystemExit), mock.patch('sys.stderr'):
            self.args('--jaic', 'jaic', '--release', 'v0.45.0')

    def test_run_refuses_before_downloading_a_release(self):
        with mock.patch.object(wiki_release, 'jaic') as download, mock.patch.object(wiki_release, 'latest') as latest:
            with self.assertRaisesRegex(ValueError, 'untrusted'):
                wiki_record.run(self.args('--no-sandbox'))
        download.assert_not_called()
        latest.assert_not_called()

    def test_the_arguments_of_a_pass_time_runs_only_and_pass_the_backends(self):
        with tempfile.TemporaryDirectory() as folder:
            args = wiki_record.compile_arguments(self.args('--repeat', '3'), Path(folder), Path('jaic'), 'build',
                                                 ['ray-tracer/build'], 'build', ['llvm', 'cranelift'])
        self.assertEqual((args.modes, args.backends, args.build_once, args.repeat, args.no_sandbox),
                         ('build', 'llvm,cranelift', True, 3, False))


class CheckoutBuildTests(unittest.TestCase):
    sha = 'ab' * 20

    def git(self, status: str):
        def fake(argv, **kwargs):
            out = status if argv[1] == 'status' else self.sha + '\n'
            return subprocess.CompletedProcess(argv, 0, out, '')
        return mock.patch.object(wiki_record.subprocess, 'run', side_effect=fake)

    def test_a_tree_with_uncommitted_changes_is_refused(self):
        with tempfile.TemporaryDirectory() as folder:
            binary = Path(folder) / 'jaic'
            binary.write_text('', encoding='utf-8')
            with self.git(' M stdlib/Basic.jai\n'), self.assertRaisesRegex(ValueError, 'commit or stash'):
                wiki_record.checkout_build(binary)

    def test_a_clean_tree_gives_the_head_commit(self):
        with tempfile.TemporaryDirectory() as folder:
            binary = Path(folder) / 'jaic'
            binary.write_text('', encoding='utf-8')
            with self.git(''):
                self.assertEqual(wiki_record.checkout_build(binary), (binary.resolve(), self.sha))

    def test_a_relative_path_is_made_absolute(self):
        with tempfile.TemporaryDirectory() as folder, contextlib.chdir(folder):
            (Path(folder) / 'jaic').write_text('', encoding='utf-8')
            with self.git(''):
                compiler, _ = wiki_record.checkout_build(Path('jaic'))
        self.assertTrue(compiler.is_absolute())

    def test_a_missing_jaic_says_to_build_it(self):
        with self.assertRaisesRegex(ValueError, 'just build'):
            wiki_record.checkout_build(Path('nowhere') / 'jaic')


class PrivacyTests(unittest.TestCase):
    def test_scrub_removes_paths(self):
        home = Path.home()
        text = wiki_record.scrub(f'cannot read {home}/work/a.jai and {ROOT}/stdlib and C:\\Users\\x\\y.jai')
        self.assertNotIn(str(home), text)
        self.assertNotIn(str(ROOT), text)
        self.assertNotIn('C:\\', text)
        self.assertEqual(wiki_record.scrub('x' * 500), 'x' * 300)

    def test_recorded_json_names_no_home_or_repo_path(self):
        report = Report('compile', {'repeat': 5, 'warmup': 1}, {'jaic': {'version': 'jaic 0.3.1', 'path': str(ROOT)}})
        report.results['hello/check/jaic'] = Result.failed(f'cannot read {Path.home()}/x and {ROOT}/stdlib/Basic')
        report.results['focus/build/jaic.llvm'] = Result(
            wall=Stat.of([1.0, 1.1]), cpu=Stat.of([1.0]), rss_mib=Stat.of([50.0]),
            detail={'front end': Stat.of([0.5])}, info={'source': {'lines': 100}, 'binary_bytes': 4096})
        data = wiki_record.platform_result([report], Path(tempfile.gettempdir()), {'release': 'v0.45.0'})
        text = json.dumps(data)
        for private in (str(Path.home()), str(ROOT), str(Path.home().resolve()), str(ROOT.resolve())):
            self.assertNotIn(private, text)
        self.assertEqual(wiki_record.leaks(data), [])
        self.assertEqual(data['results']['focus/build/llvm']['lines_per_second']['front end'], 200.0)
        self.assertEqual(data['results']['hello/check']['status'], 'failed')

    def test_a_host_name_is_found_as_a_whole_token_only(self):
        for host in ('mac', 'Mac', 'mac-mini', 'macbook'):
            with self.subTest(host=host):
                labels = {'os': 'macOS 15', 'cpu': 'Apple M-series', 'platform': 'macos-arm64', 'kind': 'macbookpro'}
                self.assertEqual(wiki_record.leaks(labels, [host]), [])
                self.assertEqual(len(wiki_record.leaks({'note': f'built on {host.upper()}.'}, [host])), 1)

    def test_a_build_another_backend_wrote_is_not_a_result_of_the_one_asked_for(self):
        report = Report('compile', {'repeat': 1, 'warmup': 0}, {'jaic': {}})
        report.results['focus/build/jaic.cranelift'] = Result(
            wall=Stat.of([1.0]), cpu=Stat.of([1.0]), rss_mib=Stat.of([5.0]), info={'backend_used': 'cranelift'})
        report.results['focus/optimized/jaic.cranelift'] = Result(
            wall=Stat.of([1.0]), cpu=Stat.of([1.0]), rss_mib=Stat.of([5.0]), info={'backend_used': 'llvm', 'fallback_reason': f'no `#asm` pause, in {Path.home()}/a.jai'})
        data = wiki_record.platform_result([report], Path(tempfile.gettempdir()), {'release': 'v0.45.0'})
        self.assertEqual(list(data['results']), ['focus/build/cranelift'])
        self.assertEqual(data['fallbacks'], {'focus/optimized/cranelift': 'llvm'})
        self.assertEqual(data['fallback_reasons'], {'focus/optimized/cranelift': 'no `#asm` pause, in <path>/a.jai'})
        page = wiki_page.render({'macos-arm64': data})
        self.assertIn('- macos-arm64, `focus/optimized/cranelift`: written by llvm, not by the code generator asked '
                      'for (no `#asm` pause, in <path>/a.jai)', page)

    def test_every_result_says_which_backend_built_it(self):
        check, build, run = (Report('compile', {'repeat': 1, 'warmup': 0}, {'jaic': {}}) for _ in range(3))
        good = Result(wall=Stat.of([1.0]), cpu=Stat.of([1.0]), rss_mib=Stat.of([5.0]), info={'binary_bytes': 10})
        check.results['hello/check/jaic'] = good
        build.results['hello/build/jaic.cranelift'] = good
        build.results['hello/build/jaic.llvm'] = good
        run.results['ray-tracer/run-build/jaic.other'] = good
        data = wiki_record.platform_result([build, check, run], Path(tempfile.gettempdir()), {'release': 'v0.45.0'})
        self.assertEqual({key: value['backend'] for key, value in data['results'].items()},
                         {'hello/check': None, 'hello/build/llvm': 'llvm', 'hello/build/cranelift': 'cranelift',
                          'ray-tracer/run-build/other': 'other'})
        self.assertEqual(list(data['results']), ['hello/check', 'hello/build/llvm', 'hello/build/cranelift',
                                                 'ray-tracer/run-build/other'])
        self.assertEqual(data['results']['ray-tracer/run-build/other']['executable_bytes'], 10)

    def test_a_result_with_a_path_is_refused(self):
        with self.assertRaises(ValueError):
            wiki_record.assert_private({'jaic': {'version': f'{Path.home()}/bin/jaic'}})
        with self.assertRaises(ValueError):
            wiki_record.assert_private({'host': {'cpu': f'{Path.home()}/cpu'}})


def git(folder: Path, *args: str) -> str:
    done = subprocess.run(['git', '-C', str(folder), '-c', 'commit.gpgsign=false', '-c', 'user.name=t', '-c', 'user.email=t@example.com', *args],
                          capture_output=True, text=True, check=True, encoding='utf-8')
    return done.stdout


class PublishTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        root = Path(self.tmp.name)
        self.remote = root / 'wiki.git'
        subprocess.run(['git', 'init', '--quiet', '--bare', '--initial-branch=master', str(self.remote)], check=True)
        seed = root / 'seed'
        subprocess.run(['git', 'init', '--quiet', '--initial-branch=master', str(seed)], check=True)
        (seed / 'Home.md').write_text('home\n', encoding='utf-8')
        git(seed, 'add', '.')
        git(seed, 'commit', '--quiet', '-m', 'first page')
        git(seed, 'push', '--quiet', str(self.remote), 'master')
        self.url = self.remote.as_uri()

    def result_file(self, platform: str, scale: float = 1.0) -> Path:
        path = Path(self.tmp.name) / f'{platform}.json'
        path.write_text(json.dumps(fake_result(platform, scale)), encoding='utf-8')
        return path

    def test_publish_stores_the_file_renders_the_page_and_skips_a_repeat(self):
        self.assertEqual(wiki.publish(self.result_file('macos-arm64'), self.url), 'pushed')
        self.assertEqual(wiki.publish(self.result_file('linux-x64', 2.0), self.url), 'pushed')
        self.assertEqual(wiki.publish(self.result_file('linux-x64', 2.0), self.url), 'unchanged')
        log = git(self.remote, 'log', '--format=%s').splitlines()
        self.assertEqual(log, ['Benchmarks: linux-x64', 'Benchmarks: macos-arm64', 'first page'])
        files = git(self.remote, 'ls-tree', '-r', '--name-only', 'master').split()
        self.assertEqual(files, ['Benchmarks.md', 'Home.md', 'benchmarks/linux-x64.json', 'benchmarks/macos-arm64.json'])
        page = git(self.remote, 'show', 'master:Benchmarks.md')
        self.assertIn('| Program | Mode | Backend | linux-x64 | macos-arm64 |', page)

    def test_publish_takes_a_file_recorded_at_a_commit(self):
        path = Path(self.tmp.name) / 'commit.json'
        data = fake_result('macos-arm64')
        data['jaic'] = {'commit': 'cd' * 20, 'version': 'jaic 0.3.1'}
        path.write_text(json.dumps(data), encoding='utf-8')
        self.assertEqual(wiki.publish(path, self.url), 'pushed')
        self.assertIn('main@cdcdcdcdc', git(self.remote, 'show', 'master:Benchmarks.md'))
        data['jaic'] = {'commit': 'cd' * 5}
        path.write_text(json.dumps(data), encoding='utf-8')
        with self.assertRaisesRegex(wiki.WikiError, 'neither'):
            wiki.publish(path, self.url)

    def test_a_missing_wiki_says_to_create_the_first_page(self):
        with self.assertRaises(wiki.WikiError) as caught:
            wiki.publish(self.result_file('macos-arm64'), (Path(self.tmp.name) / 'nope.git').as_uri())
        self.assertIn('git clone failed', str(caught.exception))

    def test_the_not_found_answer_of_github_means_no_first_page(self):
        self.assertIn('first page', wiki.NO_WIKI)
        self.assertTrue(wiki.re.search(r'not found|404', 'remote: Repository not found.', wiki.re.IGNORECASE))

    def test_bad_results_are_refused(self):
        bad = Path(self.tmp.name) / 'bad.json'
        bad.write_text(json.dumps({**fake_result('../x'), 'platform': '../x'}), encoding='utf-8')
        with self.assertRaises(wiki.WikiError):
            wiki.publish(bad, self.url)
        bad.write_text(json.dumps({**fake_result('linux-x64'), 'jaic': {'version': 'jaic 0.45.0'}}), encoding='utf-8')
        with self.assertRaisesRegex(wiki.WikiError, 'neither a published release nor a commit'):
            wiki.publish(bad, self.url)
        bad.write_text(json.dumps({'format': 9}), encoding='utf-8')
        with self.assertRaises(wiki.WikiError):
            wiki.publish(bad, self.url)

    def test_the_token_is_a_header_in_the_environment_and_never_in_the_arguments(self):
        with mock.patch.dict(os.environ, {}, clear=True):
            env = wiki.git_environment('s3cret', 'https://github.com/x/y.wiki.git')
            self.assertEqual((env['GIT_CONFIG_COUNT'], env['GIT_CONFIG_KEY_0']), ('1', 'http.extraheader'))
            self.assertNotIn('s3cret', env['GIT_CONFIG_VALUE_0'])  # it is base64 of x-access-token:s3cret
            self.assertNotIn('GIT_CONFIG_COUNT', wiki.git_environment('s3cret', 'file:///x'))
        with mock.patch.dict(os.environ, {'GIT_CONFIG_COUNT': '1', 'GIT_CONFIG_KEY_0': 'a.b', 'GIT_CONFIG_VALUE_0': 'c'}):
            env = wiki.git_environment('s3cret', 'https://github.com/x/y.wiki.git')
            self.assertEqual((env['GIT_CONFIG_COUNT'], env['GIT_CONFIG_KEY_0'], env['GIT_CONFIG_KEY_1']),
                             ('2', 'a.b', 'http.extraheader'))
        with self.assertRaises(wiki.WikiError) as caught:
            wiki.git(None, ['clone', 'file:///nonexistent/s3cret'], {}, 's3cret')
        self.assertNotIn('s3cret', str(caught.exception))


if __name__ == '__main__':
    unittest.main()
