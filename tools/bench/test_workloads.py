import json
import os
import sys
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from toolkit.repo import ROOT
from bench import workloads


class CopyInTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.base = Path(self.temp.name).resolve()
        self.addCleanup(self.temp.cleanup)
        self.corpus = self.base / 'corpus' / 'upstream'
        (self.corpus / 'lib').mkdir(parents=True)
        (self.corpus / 'lib' / 'lib.jai').write_text('lib', encoding='utf-8')
        (self.corpus / 'app' / 'modules').mkdir(parents=True)
        (self.corpus / 'app' / 'main.jai').write_text('main', encoding='utf-8')

    def test_a_link_to_a_sibling_is_copied_as_its_contents(self):
        os.symlink('../../lib', self.corpus / 'app' / 'modules' / 'lib')
        copy = workloads.copy_in(self.corpus / 'app', self.base / 'scratch')
        self.assertEqual((copy / 'modules' / 'lib' / 'lib.jai').read_text(encoding='utf-8'), 'lib')

    def test_an_absolute_link_from_another_machine_is_found_in_this_corpus(self):
        os.symlink('C:/Users/someone/projects/jai/corpus/upstream/lib', self.corpus / 'app' / 'modules' / 'lib')
        with mock.patch.object(workloads, 'CORPUS', self.corpus):
            copy = workloads.copy_in(self.corpus / 'app', self.base / 'scratch')
        self.assertEqual((copy / 'modules' / 'lib' / 'lib.jai').read_text(encoding='utf-8'), 'lib')

    def test_a_link_that_leads_nowhere_says_so(self):
        os.symlink('/gone/elsewhere/lib', self.corpus / 'app' / 'modules' / 'lib')
        with mock.patch.object(workloads, 'CORPUS', self.corpus), self.assertRaisesRegex(FileNotFoundError, 'fetch_upstreams'):
            workloads.copy_in(self.corpus / 'app', self.base / 'scratch')


class SetupToolTests(unittest.TestCase):
    def forbear(self):
        project = workloads.CorpusProject('gabrielmfern--forbear', ('forbear-tests',))
        return project

    def test_a_workload_whose_setup_tools_are_missing_is_unavailable_with_the_reason(self):
        with tempfile.TemporaryDirectory() as folder:
            project = self.forbear()
            with mock.patch.object(workloads, 'CORPUS', Path(folder)), mock.patch('shutil.which', return_value=None):
                (Path(folder) / project.project).mkdir()
                reason = project.available()
        self.assertIn('setup needs', reason)
        for tool in ('sh', 'clang', 'ar'):
            self.assertIn(tool, reason)

    def test_a_failed_setup_command_stops_the_run(self):
        failures = {
            'cannot start': mock.Mock(side_effect=FileNotFoundError('sh')),
            'exits 2': mock.Mock(return_value=subprocess.CompletedProcess(['sh'], 2, b'', b'ar: no such file\n')),
        }
        for name, run in failures.items():
            with self.subTest(name), tempfile.TemporaryDirectory() as folder:
                base = Path(folder)
                (base / 'upstream' / 'gabrielmfern--forbear').mkdir(parents=True)
                project = self.forbear()
                with mock.patch.object(workloads, 'CORPUS', base / 'upstream'), \
                        mock.patch('subprocess.run', run), self.assertRaises(SystemExit) as stopped:
                    project.materialize(base / 'scratch')
                self.assertIn('forbear-tests: the setup command', str(stopped.exception))
                self.assertIn('ar: no such file' if name == 'exits 2' else 'sh', str(stopped.exception))

    def test_tools_that_are_installed_leave_it_available(self):
        with tempfile.TemporaryDirectory() as folder:
            project = self.forbear()
            with mock.patch.object(workloads, 'CORPUS', Path(folder)), mock.patch('shutil.which', return_value='/bin/x'):
                (Path(folder) / project.project).mkdir()
                self.assertEqual(project.available(), '')


class NativeLibraryTests(unittest.TestCase):
    """A project that links built native libraries gets what the upstream smoke gives it
    (`smoke` in corpus/upstreams.json): the library folder, and the platform's prebuilt files."""

    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.base = Path(self.temp.name).resolve()
        self.corpus = self.base / 'upstream'
        (self.corpus / 'app' / 'modules').mkdir(parents=True)
        self.libs = self.base / 'native-libs' / 'windows-x64'
        self.smoke = self.base / 'smoke.json'
        self.smoke.write_text(json.dumps({'projects': [{'repository': 'app', 'smoke': [{'id': 'app', 'platform_files': {
            'windows-x64': {'app/modules/bin/freetype.lib': '{native_libs}/freetype.lib'}}}]}]}), encoding='utf-8')
        self.project = workloads.CorpusProject('app', native_libs=True)
        for patch in (mock.patch.object(workloads, 'CORPUS', self.corpus),
                      mock.patch.object(workloads, 'UPSTREAM_SMOKE', self.smoke),
                      mock.patch.object(workloads, 'native_libs_dir', return_value=self.libs),
                      mock.patch.object(workloads, 'host_platform', return_value='windows-x64')):
            patch.start()
            self.addCleanup(patch.stop)

    def test_missing_libraries_name_the_command_that_builds_them(self):
        self.assertIn('build_native_libs.py', self.project.available())
        self.libs.mkdir(parents=True)
        self.assertIn('freetype.lib', self.project.available())
        self.assertIn('build_native_libs.py', self.project.available())

    def test_the_platform_files_are_staged_into_the_copy(self):
        self.libs.mkdir(parents=True)
        (self.libs / 'freetype.lib').write_text('lib', encoding='utf-8')
        self.assertEqual(self.project.available(), '')
        copy = self.project.materialize(self.base / 'scratch')
        self.assertEqual((copy / 'modules' / 'bin' / 'freetype.lib').read_text(encoding='utf-8'), 'lib')

    def test_the_compilers_find_the_libraries(self):
        env = self.project.environment({'PATH': 'C:/Windows'})
        self.assertEqual(env['JAIC_NATIVE_LIBS'], str(self.libs))
        with mock.patch.object(workloads.sys, 'platform', 'win32'):
            env = self.project.environment({'PATH': 'C:/Windows'})
        self.assertEqual(env['PATH'], os.pathsep.join([str(self.libs), 'C:/Windows']))
        self.assertEqual(workloads.CorpusProject('app').environment({'PATH': 'x'}), {'PATH': 'x'})


class NativeLibsDirTests(unittest.TestCase):
    def test_the_environment_names_the_libraries_of_the_compiler_under_test(self):
        with mock.patch.dict(os.environ, {'JAIC_NATIVE_LIBS': '/release/native-libs/linux-x64'}):
            self.assertEqual(workloads.native_libs_dir(), Path('/release/native-libs/linux-x64'))
        # Only the one variable is removed: Windows names the host's CPU in the environment.
        with mock.patch.dict(os.environ):
            os.environ.pop('JAIC_NATIVE_LIBS', None)
            self.assertEqual(workloads.native_libs_dir().name, workloads.host_platform())

    def test_a_linked_worktree_reads_the_libraries_it_builds_into_its_own_target(self):
        from bench import cmd_compile, library_compare
        from native_libs import build_native_libs

        with tempfile.TemporaryDirectory() as tmp, mock.patch.dict(os.environ), \
                mock.patch('repo_output.main_checkout', return_value=Path(tmp) / 'main'), \
                mock.patch('repo_output.ROOT', Path(tmp) / 'worktree'):
            os.environ.pop('JAIC_NATIVE_LIBS', None)
            built = build_native_libs.output_dir()
            built.mkdir(parents=True)

            self.assertEqual(workloads.native_libs_dir(), built)
            self.assertEqual(library_compare.native_libraries({})['JAIC_NATIVE_LIBS'], str(built))
            compiler = mock.Mock(path=Path(tmp) / 'bin' / 'jaic')
            self.assertIn(built.parent, cmd_compile.install_reads(compiler))


class SandboxedCompilerTests(unittest.TestCase):
    def test_the_compile_benchmark_imports_with_only_tools_on_the_path(self):
        done = subprocess.run([sys.executable, '-c', 'import bench.cmd_compile'], cwd=ROOT / 'tools',
                              capture_output=True, text=True, encoding='utf-8')

        self.assertEqual(done.returncode, 0, done.stderr)

    def test_a_compiler_reads_the_llvm_install_it_links_with(self):
        from bench import cmd_compile

        with tempfile.TemporaryDirectory() as llvm, tempfile.TemporaryDirectory() as tmp, \
                mock.patch.dict(os.environ, {'LLVM_PREFIX': llvm}):
            compiler = mock.Mock(path=Path(tmp) / 'bin' / 'jaic')

            self.assertIn(Path(llvm), cmd_compile.install_reads(compiler))


if __name__ == '__main__':
    unittest.main()
