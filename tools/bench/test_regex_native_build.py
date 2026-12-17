import importlib.util
import tempfile
import unittest
from pathlib import Path
from unittest import mock

BUILD = Path(__file__).resolve().parents[2] / 'benchmarks' / 'compare' / 'regex' / 'native' / 'build.py'
spec = importlib.util.spec_from_file_location('regex_native_build', BUILD)
build = importlib.util.module_from_spec(spec)
spec.loader.exec_module(build)


class RegexNativeBuildTests(unittest.TestCase):
    def test_a_missing_cargo_says_how_to_install_rust(self):
        with tempfile.TemporaryDirectory() as tmp, mock.patch.object(build.shutil, 'which', return_value=None), \
                self.assertRaisesRegex(build.BuildError, 'rustup'):
            build.build(Path(tmp), ['rust'])

    def test_a_missing_library_says_what_to_install(self):
        with tempfile.TemporaryDirectory() as tmp, \
                mock.patch.object(build.shutil, 'which', return_value='/usr/bin/pkg-config'), \
                mock.patch.object(build.subprocess, 'run', return_value=mock.Mock(returncode=1)), \
                self.assertRaisesRegex(build.BuildError, 'libhyperscan-dev'):
            build.build(Path(tmp), ['hyperscan'])

    def test_a_missing_pkg_config_says_how_to_install_it(self):
        with tempfile.TemporaryDirectory() as tmp, mock.patch.object(build.shutil, 'which', return_value=None), \
                self.assertRaisesRegex(build.BuildError, 'pkg-config'):
            build.build(Path(tmp), ['re2'])

    def test_an_unknown_engine_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp, self.assertRaisesRegex(build.BuildError, 'unknown engines'):
            build.build(Path(tmp), ['pcre'])

    def test_every_engine_has_its_source(self):
        for engine in ('re2', 'pcre2', 'ctre', 'hyperscan'):
            self.assertTrue((BUILD.parent / 'cpp' / f'{engine}.cpp').is_file(), engine)
        self.assertTrue((BUILD.parent / 'rust' / 'Cargo.lock').is_file())

    def test_the_pinned_ctre_commit_is_a_full_hash(self):
        self.assertRegex(build.CTRE_COMMIT, r'^[0-9a-f]{40}$')
