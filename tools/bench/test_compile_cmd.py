import argparse
import os
import signal
import sys
import tempfile
import time
import unittest
from unittest import mock
from pathlib import Path

from bench import cmd_compile
from bench.cmd_compile import (Attempt, Job, JobRunner, codegen_rates, first_difference, normalized, plan_jobs,
                               stage_stats)
from bench.dialects import (Compiler, Invocation, JaicDialect, Mode, Request, executable_file, expand, host_target,
                            parse_compiler)
from bench.measure import Run, run_measured
from bench.stages import Bucket
from bench.stats import Stat
from bench.workloads import Category, Plan, RepoDirectory, Workload, all_workloads


def run(wall=1.0, returncode=0, stdout='', stderr='', timed_out=False):
    return Run(wall=wall, cpu=wall, rss_mib=10.0, returncode=returncode, stdout=stdout, stderr=stderr, timed_out=timed_out)


def runner(*names):
    args = argparse.Namespace(timeout=10, warmup=1, repeat=2, no_sandbox=True, build_once=False)
    compilers = [Compiler(name, Path('/x') / name, JaicDialect()) for name in names]
    return JobRunner(compilers, Path('/tmp'), args)


def job(compare_output=True):
    workload = Workload('w', Category.STARTUP, RepoDirectory(Path('.')), {Mode.BUILD: Plan('w.jai')},
                        compare_output=compare_output)
    return Job(workload, Mode.BUILD)


class TimeRunsTests(unittest.TestCase):
    def setup(self, *names):
        built = runner(*names)
        built.args.build_once = True
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        invocations = {}
        for name in names:
            exe = Path(folder.name) / name
            exe.write_bytes(b'x' * 100)
            invocations[name] = mock.Mock(executable=exe, cwd=Path(folder.name))
        workload = Workload('w', Category.REAL_PROJECT, RepoDirectory(Path('.')), {Mode.BUILD: Plan('w.jai')},
                            compare_output=True, runtime=True, run_args=('--frames', '3'))
        return built, Job(workload, Mode.BUILD), invocations

    def test_it_times_only_the_runs_with_the_programs_arguments_and_keys_them_by_run_mode(self):
        built, work, invocations = self.setup('jaic.llvm', 'jaic.cranelift')
        with mock.patch.object(JobRunner, 'measure', return_value=run(wall=2.0)) as measure:
            results = built.time_runs(work, built.compilers, invocations, {'source': {}})
        self.assertEqual(sorted(results), ['w/run-build/jaic.cranelift', 'w/run-build/jaic.llvm'])
        result = results['w/run-build/jaic.llvm']
        self.assertEqual((result.wall.n, result.wall.median, result.info['binary_bytes']), (2, 2.0, 100))
        # The attempt already ran each program once, so warmup=1 adds none; two timed rounds run both.
        self.assertEqual(measure.call_count, 4)
        self.assertEqual(measure.call_args.args[0][1:], ['--frames', '3'])
        self.assertTrue(measure.call_args.kwargs['program'])

    def test_warmup_runs_come_first_and_are_not_timed(self):
        built, work, invocations = self.setup('jaic')
        built.args.warmup = 3
        with mock.patch.object(JobRunner, 'measure', return_value=run()) as measure:
            results = built.time_runs(work, built.compilers, invocations, {})
        self.assertEqual(measure.call_count, 2 + 2)
        self.assertEqual(results['w/run-build/jaic'].wall.n, 2)

    def test_a_failing_run_fails_the_row_and_a_compiler_that_does_not_run_is_left_out(self):
        built, work, invocations = self.setup('jaic.llvm', 'jaic.other')
        built.compilers[1] = Compiler('jaic.other', Path('/x/other'), JaicDialect(), runs=False)
        with mock.patch.object(JobRunner, 'measure', return_value=run(returncode=1, stderr='boom')):
            results = built.time_runs(work, built.compilers, invocations, {})
        self.assertEqual(list(results), ['w/run-build/jaic.llvm'])
        self.assertEqual(results['w/run-build/jaic.llvm'].status.value, 'failed')
        self.assertIn('the program failed', results['w/run-build/jaic.llvm'].reason)


class BackendTagTests(unittest.TestCase):
    def test_results_note_the_backend_their_compiler_used(self):
        from bench.cmd_compile import tag_backends
        from bench.results import Result
        results = {'w/build/a': Result(info={}), 'w/run-build/a': Result(info={}), 'w/check/b': Result(info={})}
        attempts = {'a': Attempt(run(), [], backend='llvm'), 'b': Attempt(run(), [])}
        tag_backends(results, attempts)
        self.assertEqual([r.info.get('backend_used') for r in results.values()], ['llvm', 'llvm', None])

    def test_a_code_generator_line_without_a_version_is_read(self):
        verbose = Run(wall=1, cpu=1, rss_mib=1, returncode=0, stdout='', stderr='  backend    other\n')
        self.assertEqual(JaicDialect().backend_used(verbose), 'other')

    def test_a_build_is_first_run_asking_the_compiler_for_its_code_generator(self):
        built = runner('a')
        invocation = Invocation(['jaic', 'main.jai', '-o', '-', 'release'], Path('.'))
        verbose = Run(wall=1, cpu=1, rss_mib=1, returncode=0, stdout='', stderr='  backend    cranelift 0.1\n')
        with mock.patch.object(JobRunner, 'compile', return_value=verbose) as compile_:
            attempt = built.attempt(job(compare_output=False), built.compilers[0], invocation)
        self.assertEqual(attempt.backend, 'cranelift')
        self.assertEqual(compile_.call_args.args[1].command[:3], ['jaic', '-verbose', 'main.jai'])
        # The compiler's own flags stay before the metaprogram's arguments.
        self.assertEqual(compile_.call_args.args[1].command[-2:], ['-', 'release'])


class GateTests(unittest.TestCase):
    def test_agreeing_compilers_pass(self):
        attempts = {'a': Attempt(run(), ['1', '2']), 'b': Attempt(run(), ['1', '2'])}
        self.assertEqual(runner('a', 'b').gate(job(), attempts), '')

    def test_a_compiler_that_fails_to_build_names_itself_and_why(self):
        attempts = {'a': Attempt(run(), ['1']), 'ref': Attempt(run(returncode=1), [], 'exit 1: unknown syntax')}
        self.assertEqual(runner('a', 'ref').gate(job(), attempts), 'ref: exit 1: unknown syntax')

    def test_different_output_is_reported_with_the_first_difference(self):
        attempts = {'a': Attempt(run(), ['x', 'one']), 'b': Attempt(run(), ['x', 'two'])}
        reason = runner('a', 'b').gate(job(), attempts)
        self.assertIn('output differs (a vs b)', reason)
        self.assertIn("line 2: 'one' vs 'two'", reason)

    def test_a_compiler_that_does_not_run_its_programs_is_not_compared(self):
        r = runner('a', 'b')
        r.compilers[1] = Compiler('b', Path('/x/b'), JaicDialect(), ('-target', 'x'), runs=False)
        attempts = {'a': Attempt(run(), ['x']), 'b': Attempt(run(), ['compiler output'])}
        self.assertEqual(r.gate(job(), attempts), '')

    def test_output_is_not_compared_when_the_workload_does_not_ask(self):
        attempts = {'a': Attempt(run(), ['x']), 'b': Attempt(run(), ['y'])}
        self.assertEqual(runner('a', 'b').gate(job(compare_output=False), attempts), '')

    def test_linker_import_library_line_is_not_compiler_output(self):
        text = 'ok\n   Creating library C:\\x\\a.lib and object C:\\x\\a.exp\n'
        self.assertEqual(normalized(text), ['ok'])
        self.assertEqual(normalized('Creating library of things\n'), ['Creating library of things'])

    def test_helpers(self):
        self.assertEqual(normalized('a  \n\n b\n'), ['a', ' b'])
        self.assertEqual(first_difference(['a'], ['a', 'b']), "1 lines vs 2 lines, the first extra one 'b'")


class StageStatTests(unittest.TestCase):
    def test_median_per_bucket_over_rounds(self):
        stats = stage_stats([{Bucket.TOTAL: 1.0, Bucket.LINK: 0.1}, {Bucket.TOTAL: 3.0, Bucket.LINK: 0.3},
                             {Bucket.TOTAL: 2.0, Bucket.LINK: 0.2}])
        self.assertEqual(stats['total'].median, 2.0)
        self.assertAlmostEqual(stats['link'].median, 0.2)
        self.assertNotIn('codegen', stats)


class CodegenRateTests(unittest.TestCase):
    def test_rates_are_per_median_codegen_second(self):
        rates = codegen_rates((3, 9000), 300, Stat.of([0.1, 0.3, 0.2]))
        self.assertEqual(rates['codegen_ir_instructions'], 9000)
        self.assertAlmostEqual(rates['codegen_lines_per_second'], 1500)
        self.assertAlmostEqual(rates['codegen_ir_per_second'], 45000)

    def test_a_build_without_native_code_has_no_rates(self):
        self.assertEqual(codegen_rates(None, 300, Stat.of([0.1])), {})
        self.assertEqual(codegen_rates((1, 10), 300, None), {'codegen_ir_instructions': 10})


class ExpandTests(unittest.TestCase):
    def test_one_compiler_per_backend_and_target(self):
        compilers = expand([Compiler('jaic', Path('/x/jaic'))], ['llvm', 'other'], ['a-b-c'])
        self.assertEqual([c.name for c in compilers], ['jaic.llvm.a-b-c', 'jaic.other.a-b-c'])
        self.assertEqual(compilers[1].flags, ('-backend', 'other', '-target', 'a-b-c'))
        self.assertFalse(compilers[0].runs)

    def test_the_host_target_runs_its_programs(self):
        host = host_target()
        compilers = expand([Compiler('jaic', Path('/x/jaic'))], [], [host] if host else [])
        self.assertTrue(all(c.runs for c in compilers))

    def test_nothing_to_expand_keeps_the_compilers(self):
        compilers = [Compiler('jaic', Path('/x/jaic'))]
        self.assertEqual(expand(compilers, [], []), compilers)


class DialectTests(unittest.TestCase):
    def request(self, mode, args=(), redirect=True):
        return Request(Path('/w/main.jai'), Path('/w'), mode, tuple(args), Path('/s'), redirect)

    def test_jaic_modes(self):
        dialect = JaicDialect()
        compiler = Path('/bin/jaic')
        self.assertEqual(dialect.invocation(compiler, self.request(Mode.CHECK)).command,
                         [str(compiler), 'main.jai', '-check', '-timings_raw'])
        self.assertEqual(dialect.invocation(compiler, self.request(Mode.INTERP)).command[2], '-interp')
        build = dialect.invocation(compiler, self.request(Mode.OPTIMIZED))
        self.assertEqual(build.command, [str(compiler), 'main.jai', '-o', '-timings_raw', '-exe', str(Path('/s/program'))])
        self.assertEqual(build.executable, executable_file(Path('/s')))

    def test_compiler_flags_follow_the_mode(self):
        command = JaicDialect().invocation(Path('jaic'), self.request(Mode.BUILD), ('-backend', 'other')).command
        self.assertEqual(command[2:5], ['-backend', 'other', '-timings_raw'])

    def test_codegen_input_comes_from_the_timings_report(self):
        dialect = JaicDialect()
        self.assertEqual(dialect.codegen_input(run(stderr='jaic-timing: total 1 1\njaic-codegen-input: 12 3456\n')),
                         (12, 3456))
        self.assertIsNone(dialect.codegen_input(run(stderr='jaic-timing: total 1 1\n')))

    def test_codegen_stages_come_from_the_timings_report(self):
        text = 'jaic-codegen-stage: lower 0.010000 0.030000 4\njaic-codegen-stage: emit 0.020000 0.070000 4\n'
        self.assertEqual(JaicDialect().codegen_stages(run(stderr=text)), {'lower': (0.01, 0.03), 'emit': (0.02, 0.07)})
        self.assertEqual(JaicDialect().codegen_stages(run(stderr='')), {})

    def test_timings_come_before_the_metaprogram_arguments(self):
        command = JaicDialect().invocation(Path('jaic'), self.request(Mode.BUILD, ['release'], redirect=False)).command
        self.assertEqual(command[command.index('-timings_raw'):], ['-timings_raw', '-', 'release'])
        self.assertNotIn('-exe', command)

    def test_a_compiler_is_named_and_pointed_at_a_path(self):
        self.assertEqual(parse_compiler('a=/x/jaic').name, 'a')
        self.assertEqual(parse_compiler('a=/x/jaic').dialect.name, 'jaic')
        with self.assertRaises(ValueError):
            parse_compiler('no-path')

    def test_jaic_detail_total_is_the_wall_time(self):
        self.assertEqual(JaicDialect().detail(run(wall=0.7, stderr='no timings here')), {Bucket.TOTAL: 0.7})
        stages = JaicDialect().detail(run(wall=0.7, stderr='jaic-timing: front end 0.4 1\njaic-timing: total 0.5 1\n'))
        self.assertEqual(stages[Bucket.TOTAL], 0.7)  # the process, which includes start-up the compiler does not time
        self.assertAlmostEqual(stages[Bucket.OTHER], 0.3)

    def test_jaic_instruction_count_comes_from_the_profile_line(self):
        dialect = JaicDialect()
        self.assertEqual(dialect.instruction_count(run(stderr='x\ninterpreter profile: 119840746 instructions\n')), 119840746)
        self.assertIsNone(dialect.instruction_count(run(stderr='nothing')))


class WorkloadTests(unittest.TestCase):
    def test_names_are_unique_and_modes_valid(self):
        workloads = all_workloads()
        names = [w.name for w in workloads]
        self.assertEqual(len(names), len(set(names)))
        for w in workloads:
            self.assertTrue(w.plans, w.name)
            self.assertNotIn('/', w.name)

    def test_every_category_has_a_workload(self):
        self.assertEqual({w.category for w in all_workloads()}, set(Category))

    def test_selection(self):
        args = argparse.Namespace(modes='check', only='hello', categories='')
        self.assertEqual([j.key for j in plan_jobs(args)], ['hello/check'])
        args = argparse.Namespace(modes='interp', only='', categories='interpreter')
        self.assertTrue(all(j.mode is Mode.INTERP for j in plan_jobs(args)))

    def test_runtime_workloads_are_buildable(self):
        for w in all_workloads():
            if w.runtime:
                self.assertTrue(any(m.writes_executable for m in w.modes), w.name)


PYTHON = sys.executable


class MeasureTests(unittest.TestCase):
    def test_a_finished_process_reports_status_output_and_resources(self):
        code = 'import sys; print("out"); print("err", file=sys.stderr); sys.exit(3)'
        result = run_measured([PYTHON, '-c', code])
        self.assertEqual((result.returncode, result.stdout.strip(), result.stderr.strip()), (3, 'out', 'err'))
        self.assertFalse(result.ok)
        self.assertGreater(result.rss_mib, 0)
        self.assertGreaterEqual(result.cpu, 0)

    def test_external_output_stream_retains_bytes_and_stays_open(self):
        code = "import os; os.write(1, b'out\\xff'); os.write(2, b'err\\xfe')"
        with tempfile.TemporaryFile() as output:
            result = run_measured([PYTHON, '-c', code], output=output)
            self.assertTrue(result.ok)
            self.assertEqual((result.stdout, result.stderr), ('', ''))
            output.write(b'end')
            output.seek(0)
            self.assertEqual(output.read(), b'out\xfferr\xfeend')

    def test_stdin_and_timeout(self):
        echo = run_measured([PYTHON, '-c', 'import sys; sys.stdout.write(sys.stdin.read())'], stdin_bytes=b'hi')
        self.assertEqual(echo.stdout, 'hi')
        slow = run_measured([PYTHON, '-c', 'import time; time.sleep(5)'], timeout=0.2)
        self.assertTrue(slow.timed_out)
        self.assertIn('timed out', slow.failure())

    @unittest.skipIf(sys.platform == 'win32', 'resource limits are POSIX only')
    def test_limits_apply_to_the_child(self):
        import resource
        script = 'import resource; print(resource.getrlimit(resource.RLIMIT_FSIZE)[0])'
        run = run_measured([PYTHON, '-c', script], limits={resource.RLIMIT_FSIZE: 123456})
        self.assertEqual(run.stdout.strip(), '123456')

    # os.kill(pid, 0) probes on POSIX but would terminate the process on Windows; test_windows covers the job tree kill.
    @unittest.skipIf(sys.platform == 'win32', 'probes the child with os.kill(pid, 0); test_windows covers job objects')
    def test_a_timeout_kills_the_children_too(self):
        with tempfile.TemporaryDirectory() as scratch:
            pidfile = Path(scratch) / 'child.pid'
            result = run_measured(['/bin/sh', '-c', f'sleep 30 & echo $! > {pidfile}; wait'], timeout=0.5)
            self.assertTrue(result.timed_out)
            child = int(pidfile.read_text(encoding="utf-8"))
        time.sleep(0.1)
        with self.assertRaises(ProcessLookupError):
            os.kill(child, 0)

    @unittest.skipIf(sys.platform == 'win32', 'probes the child with os.kill(pid, 0); test_windows covers job objects')
    def test_children_left_behind_by_a_finished_command_are_killed(self):
        with tempfile.TemporaryDirectory() as scratch:
            pidfile = Path(scratch) / 'child.pid'
            run_measured(['/bin/sh', '-c', f'sleep 30 > /dev/null 2>&1 & echo $! > {pidfile}'])
            child = int(pidfile.read_text(encoding="utf-8"))
        time.sleep(0.1)
        with self.assertRaises(ProcessLookupError):
            os.kill(child, 0)

    @unittest.skipIf(sys.platform == 'win32', 'injects a POSIX wait4 failure; Windows uses a Job Object')
    def test_wait_failures_and_interrupts_kill_children_and_grandchildren(self):
        from bench import measure
        real_wait4 = os.wait4
        for failure in (RuntimeError("injected wait failure"), KeyboardInterrupt()):
            with self.subTest(failure=type(failure).__name__), tempfile.TemporaryDirectory() as scratch:
                ready, survived = Path(scratch) / 'ready', Path(scratch) / 'survived'
                grandchild = (f"from pathlib import Path; import time; Path({str(ready)!r}).touch(); "
                              f"time.sleep(0.5); Path({str(survived)!r}).touch()")
                child = f"import subprocess, sys, time; subprocess.Popen([sys.executable, '-c', {grandchild!r}]); time.sleep(5)"
                parent = f"import subprocess, sys, time; print('partial output', flush=True); subprocess.Popen([sys.executable, '-c', {child!r}]); time.sleep(5)"
                owner = None

                def wait(pid, flags):
                    nonlocal owner
                    owner = pid
                    if ready.exists():
                        raise failure
                    return real_wait4(pid, flags)

                try:
                    output_path = Path(scratch) / 'output.log'
                    with output_path.open('w+b') as output:
                        with mock.patch.object(measure.os, 'wait4', side_effect=wait):
                            with self.assertRaises(type(failure)):
                                run_measured([PYTHON, '-c', parent], timeout=3, output=output)
                    self.assertEqual(output_path.read_bytes(), b'partial output\n')
                    self.assertTrue(ready.exists(), 'grandchild must start before injected interruption')
                    time.sleep(0.7)
                    self.assertFalse(survived.exists(), 'grandchild outlived failed runner')
                finally:
                    # On a regression, clean only the still-owned synthetic process group.
                    if owner is not None:
                        try:
                            pid, _, _ = real_wait4(owner, os.WNOHANG)
                        except ChildProcessError:
                            pass
                        else:
                            if not pid:
                                os.killpg(owner, signal.SIGKILL)
                                real_wait4(owner, 0)

    @unittest.skipIf(sys.platform == 'win32', 'injects a POSIX interruption after wait4 reaps the parent')
    def test_interrupt_after_reap_still_kills_grandchildren(self):
        from bench import measure
        real_wait4 = os.wait4
        with tempfile.TemporaryDirectory() as scratch:
            ready, survived = Path(scratch) / 'ready', Path(scratch) / 'survived'
            grandchild = (f"from pathlib import Path; import time; Path({str(ready)!r}).touch(); "
                          f"time.sleep(0.5); Path({str(survived)!r}).touch()")
            child = f"import subprocess, sys; subprocess.Popen([sys.executable, '-c', {grandchild!r}])"
            parent = (f"import subprocess, sys, time; from pathlib import Path; subprocess.Popen([sys.executable, '-c', {child!r}]); "
                      f"ready=Path({str(ready)!r})\nwhile not ready.exists(): time.sleep(0.005)")
            reaped = False

            def wait(pid, flags):
                nonlocal reaped
                result = real_wait4(pid, flags)
                if result[0]:
                    reaped = True
                    raise KeyboardInterrupt()
                return result

            with mock.patch.object(measure.os, 'wait4', side_effect=wait):
                with self.assertRaises(KeyboardInterrupt):
                    run_measured([PYTHON, '-c', parent], timeout=3)
            self.assertTrue(reaped)
            self.assertTrue(ready.exists())
            time.sleep(0.7)
            self.assertFalse(survived.exists(), 'grandchild survived interruption after parent was reaped')

    def test_failure_text_is_the_last_lines(self):
        self.assertEqual(run(returncode=1, stderr='a\nb\nc\n').failure(), 'exit 1: b | c')


class InstallReadsTests(unittest.TestCase):
    def test_a_compiler_in_the_home_bin_does_not_open_the_home_folder(self):
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp).resolve()
            (home / 'bin').mkdir()
            compiler = mock.Mock(path=home / 'bin' / 'jaic')
            with mock.patch.object(Path, 'home', return_value=home), \
                    mock.patch.object(cmd_compile, 'library_folders', return_value=[]), \
                    mock.patch.object(cmd_compile, 'llvm_prefixes', return_value=[]):
                reads = cmd_compile.install_reads(compiler)
        self.assertNotIn(home, reads)


if __name__ == '__main__':
    unittest.main()
