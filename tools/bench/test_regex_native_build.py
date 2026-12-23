import importlib.util
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from toolkit.repo import ROOT

BUILD = ROOT / 'benchmarks' / 'compare' / 'regex' / 'native' / 'build.py'
spec = importlib.util.spec_from_file_location('regex_native_build', BUILD)
build = importlib.util.module_from_spec(spec)
spec.loader.exec_module(build)


class RegexNativeBuildTests(unittest.TestCase):
    def test_a_missing_cargo_says_how_to_install_rust(self):
        with tempfile.TemporaryDirectory() as tmp, mock.patch.object(build.shutil, 'which', return_value=None), \
                self.assertRaisesRegex(build.BuildError, 'rustup'):
            build.build(Path(tmp), ['rust'])

    def test_re2_pcre2_and_hyperscan_are_pinned_sources_not_installed_libraries(self):
        for engine, name in (('re2', 're2'), ('pcre2', 'pcre2'), ('hyperscan', 'hyperscan')):
            pin = build.PINS[engine][name]
            self.assertRegex(pin['commit'], r'^[0-9a-f]{40}$', engine)
            self.assertTrue(pin['tag'], engine)
        self.assertRegex(build.source('abseil-cpp').sha256, r'^[0-9a-f]{64}$')
        # Nothing asks pkg-config about a library the machine happens to have installed.
        self.assertFalse(hasattr(build, 'SYSTEM'))

    def test_pkg_config_looks_only_in_the_private_prefix(self):
        seen = []

        def fake(command, **options):
            seen.append(options.get('env', {}).get('PKG_CONFIG_LIBDIR'))
            return mock.Mock(returncode=0, stdout='1.0', stderr='')

        with mock.patch.object(build.shutil, 'which', return_value='/usr/bin/pkg-config'), \
                mock.patch.object(build.subprocess, 'run', side_effect=fake):
            build.pkg_config('re2', Path('/prefix/re2'))
        self.assertTrue(seen)
        self.assertEqual(set(seen), {'/prefix/re2/lib/pkgconfig'})

    def test_a_missing_cmake_says_how_to_install_it(self):
        with tempfile.TemporaryDirectory() as tmp, mock.patch.object(build.shutil, 'which', return_value=None), \
                self.assertRaisesRegex(build.BuildError, 'cmake'):
            build.build(Path(tmp), ['re2'])

    def test_hyperscan_needs_ragel_and_says_how_to_install_it(self):
        with tempfile.TemporaryDirectory() as tmp, \
                mock.patch.object(build.platform, 'machine', return_value='x86_64'), \
                mock.patch.object(build.shutil, 'which', side_effect=lambda name: None if name == 'ragel' else '/usr/bin/' + name), \
                self.assertRaisesRegex(build.BuildError, 'apt install ragel'):
            build.build(Path(tmp), ['hyperscan'])

    def test_hyperscan_without_boost_says_how_to_install_it(self):
        failure = mock.Mock(returncode=1, stdout='', stderr='Boost 1.57.0 or later not found.')
        with mock.patch.object(build.subprocess, 'run', return_value=failure), \
                self.assertRaisesRegex(build.BuildError, 'apt install libboost-dev'):
            build.run(['cmake', '-S', 'hyperscan'])

    def test_cmake_runs_in_the_work_folder_so_a_configure_step_leaves_nothing_behind(self):
        with tempfile.TemporaryDirectory() as tmp, mock.patch.object(build, 'run') as run:
            build.cmake_install(Path('source'), Path(tmp), Path(tmp) / 'prefix', [])

        self.assertEqual({call.kwargs.get('cwd') for call in run.call_args_list}, {Path(tmp)})

    def test_hyperscan_is_refused_off_x86_64(self):
        with tempfile.TemporaryDirectory() as tmp, \
                mock.patch.object(build.platform, 'machine', return_value='arm64'), \
                mock.patch.object(build.shutil, 'which', return_value='/usr/bin/tool'), \
                self.assertRaisesRegex(build.BuildError, 'only for x86_64'):
            build.build(Path(tmp), ['hyperscan'])

    def test_the_pinned_sources_are_fetched_by_commit_never_by_branch(self):
        calls = []

        def fake_run(command, **options):
            calls.append([str(part) for part in command])
            return mock.Mock(returncode=0, stdout='', stderr='')

        with tempfile.TemporaryDirectory() as tmp, mock.patch.object(build, 'run', side_effect=fake_run):
            build.fetch('pcre2', 'pcre2', Path(tmp))
        fetches = [call for call in calls if 'fetch' in call]
        self.assertEqual(len(fetches), 1)
        self.assertEqual(fetches[0][-1], build.PINS['pcre2']['pcre2']['commit'])

    def test_an_unknown_engine_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp, self.assertRaisesRegex(build.BuildError, 'unknown engines'):
            build.build(Path(tmp), ['pcre'])

    def test_every_engine_has_its_source(self):
        for engine in ('re2', 'pcre2', 'ctre', 'hyperscan'):
            self.assertTrue((BUILD.parent / 'cpp' / f'{engine}.cpp').is_file(), engine)
        self.assertTrue((BUILD.parent / 'rust' / 'Cargo.lock').is_file())

    def test_the_pinned_ctre_commit_is_a_full_hash(self):
        self.assertRegex(build.CTRE_COMMIT, r'^[0-9a-f]{40}$')
