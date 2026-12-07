import doctest
import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from bench import wiki, wiki_host, wiki_page, wiki_record, wiki_release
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
          'lines_per_second': {'front end': 10000.0, 'codegen': 13333.3, 'total': 4444.4},
          'executable_bytes': 900000, 'ir_instructions': 52000}
    return {'format': wiki_record.FORMAT, 'platform': platform, 'date': '2026-12-07T10:00:00+00:00',
            'jaic': {'release': 'v0.45.0', 'version': 'jaic 0.45.0'},
            'host': host if host is not None else {'os': 'macOS', 'os_version': '15.1', 'arch': 'arm64',
                                                   'cpu': 'Apple M2', 'cores': 8, 'threads': 8, 'ram_gib': 16.0,
                                                   'disk': 'NVMe'},
            'settings': {'repeat': 5, 'warmup': 1},
            'results': {'gen-2k/check': ok, 'gen-2k/build': {**ok, 'stages': {'front end': stat(0.2)}},
                        'hello/check': {**ok, 'wall': stat(0.012), 'source': {'lines': 3, 'procs': 1, 'structs': 0}},
                        'polymorph-explosion/build': {'status': 'failed', 'reason': 'link failed'}}}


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
        for module in (wiki_page, wiki_host, wiki_record, wiki_release):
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

    def test_page_has_a_column_per_platform_and_a_section_each(self):
        page = wiki_page.render(self.files)
        self.assertIn('|  | linux-x64 | macos-arm64 |', page)
        self.assertIn('| `gen-2k` | check | 900 ms | 220 MiB | 450 ms | 220 MiB |', page)
        self.assertIn('## linux-x64\n\nRun on 2026-12-07 with release v0.45.0, 5 timed runs', page)
        self.assertIn('## macos-arm64', page)
        self.assertIn('| `gen-2k` | check | 450 ms | 440-500 ms | 900 ms | 220 MiB | 879 KiB |', page)

    def test_order_follows_the_benchmark_set_and_platforms_are_sorted(self):
        page = wiki_page.render(self.files)
        self.assertLess(page.index('| `hello` | check |'), page.index('| `gen-2k` | check |'))
        self.assertLess(page.index('## linux-x64'), page.index('## macos-arm64'))

    def test_render_is_deterministic(self):
        self.assertEqual(wiki_page.render(self.files), wiki_page.render(dict(reversed(self.files.items()))))

    def test_missing_values_show_as_dashes(self):
        page = wiki_page.render(self.files)
        self.assertIn('| CPU | - | Apple M2 |', page)
        self.assertIn('| Cores / threads | 16 | 8 / 8 |', page)
        self.assertIn('| Disk | - | NVMe |', page)
        # gen-2k/build has only a front end stage.
        self.assertIn('| `gen-2k` | build | 200 ms | - | - | - | - |', page)
        # A workload one platform did not run, and one that failed.
        self.assertIn('- `polymorph-explosion/build` failed: link failed', page)

    def test_a_platform_without_results_or_host(self):
        page = wiki_page.render({'linux-x64': {'platform': 'linux-x64', 'results': {}}})
        self.assertIn('## linux-x64', page)
        self.assertIn('| System | - |', page)
        self.assertIn('No results', wiki_page.render({}))

    def test_write_reads_the_benchmarks_folder(self):
        with tempfile.TemporaryDirectory() as folder:
            write_wiki(Path(folder), self.files)
            page = wiki_page.write(Path(folder))
            self.assertEqual(page.name, 'Benchmarks.md')
            self.assertEqual(page.read_text(encoding='utf-8'), wiki_page.render(self.files))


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
        report.results['gen-2k/check/jaic'] = Result(wall=Stat.of([1.0, 1.1]), cpu=Stat.of([1.0]), rss_mib=Stat.of([50.0]),
                                                     detail={'front end': Stat.of([0.5])},
                                                     info={'source': {'lines': 100}, 'binary_bytes': 4096})
        data = wiki_record.platform_result(report, Path(tempfile.gettempdir()), 'v0.45.0')
        text = json.dumps(data)
        for private in (str(Path.home()), str(ROOT), str(Path.home().resolve()), str(ROOT.resolve())):
            self.assertNotIn(private, text)
        self.assertEqual(wiki_record.leaks(data), [])
        self.assertEqual(data['results']['gen-2k/check']['lines_per_second']['front end'], 200.0)
        self.assertEqual(data['results']['hello/check']['status'], 'failed')

    def test_a_result_with_a_path_is_refused(self):
        with self.assertRaises(ValueError):
            wiki_record.assert_private({'jaic': {'version': f'{Path.home()}/bin/jaic'}})
        with self.assertRaises(ValueError):
            wiki_record.assert_private({'host': {'cpu': f'{Path.home()}/cpu'}})


def git(folder: Path, *args: str) -> str:
    done = subprocess.run(['git', '-C', str(folder), '-c', 'commit.gpgsign=false', '-c', 'user.name=t', '-c', 'user.email=t@example.com', *args],
                          capture_output=True, text=True, check=True)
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
        self.assertIn('## linux-x64', page)
        self.assertIn('## macos-arm64', page)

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
        with self.assertRaisesRegex(wiki.WikiError, 'published release'):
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
