"""The Windows parts of the harness. The first group checks text builders and platform switches on any OS
(the OS calls are replaced); the second runs the real Job Object and AppContainer code and needs Windows."""
import ctypes
import dataclasses
import io
import os
import subprocess
import sys
import tarfile
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from bench import common, contain, measure, quiet, winapi, winjob, winsandbox
from bench.dialects import JaicDialect, Mode, Request, executable_file
from bench.measure import run_measured
from bench.sandbox import LAUNCHER, Sandbox, SandboxedCommand, environment
from ci import install_pinned
from toolkit.repo import ROOT

WINDOWS = sys.platform == 'win32'


class PureHelperTests(unittest.TestCase):
    def test_the_environment_block_is_sorted_ignoring_case_and_double_terminated(self):
        block = winapi.environment_block({'b': '2', 'A': '1', 'C': '3'})
        self.assertEqual(block, 'A=1\0b=2\0C=3\0\0')

    def test_busy_cores_counts_the_non_idle_share_of_all_cores(self):
        # Kernel time includes idle: 100 ticks passed on each of 4 cores' worth, 75 of them idle.
        self.assertEqual(winapi.busy_cores((0, 0, 0), (75, 80, 20), 4), 1.0)
        self.assertEqual(winapi.busy_cores((0, 0, 0), (100, 100, 0), 8), 0.0)
        self.assertEqual(winapi.busy_cores((5, 5, 5), (5, 5, 5), 8), 0.0)

    def test_units(self):
        self.assertEqual(winapi.seconds_from_100ns(25_000_000), 2.5)
        self.assertEqual(winapi.mib(3 * 2**20), 3)
        self.assertEqual([winapi.power_source_from_line_status(n) for n in (0, 1, 255)], ['battery', 'ac', 'unknown'])

    def test_windows_11_is_told_from_the_build_not_the_product_name(self):
        self.assertEqual(winapi.os_release('Windows 10 Pro', '25H2', '26200'), '11 Pro 25H2')
        self.assertEqual(winapi.os_release('Windows 10 Pro', '22H2', '19045'), '10 Pro 22H2')
        self.assertEqual(winapi.os_release('Windows 11 Home', '', ''), '11 Home')
        self.assertEqual(winapi.os_release('', '', ''), '')

    def test_the_power_plan_is_read_from_powercfg_output(self):
        text = 'Power Scheme GUID: 381b4222-f694-41f0-9685-ff5bb260df2e  (Balanced)\n'
        self.assertEqual(winapi.parse_power_scheme(text), 'Balanced')
        self.assertEqual(winapi.parse_power_scheme('nothing here'), '')


class GrantTests(unittest.TestCase):
    def test_a_folder_grant_is_inherited_and_read_only(self):
        with tempfile.TemporaryDirectory() as folder:
            command = winsandbox.grant_command(Path(folder), 'S-1-15-2-1', write=False)
        self.assertEqual(command[0], 'icacls')
        self.assertEqual(command[2:], ['/grant', '*S-1-15-2-1:(OI)(CI)(RX)'])

    def test_the_scratch_grant_modifies_and_a_file_grant_has_no_inheritance(self):
        with tempfile.TemporaryDirectory() as folder:
            self.assertEqual(winsandbox.grant_command(Path(folder), 'S-1', write=True)[-1], '*S-1:(OI)(CI)(M)')
            file = Path(folder) / 'tool.exe'
            file.write_bytes(b'')
            self.assertEqual(winsandbox.grant_command(file, 'S-1', write=False)[-1], '*S-1:(RX)')

    def test_revoking_removes_only_the_container_grants(self):
        self.assertEqual(winsandbox.revoke_command(Path('x'), 'S-1')[1:], ['x', '/remove:g', '*S-1'])

    def test_loopback_exemption_commands(self):
        self.assertEqual(winsandbox.loopback_command('S-1', True), ['CheckNetIsolation', 'LoopbackExempt', '-a', '-p=S-1'])
        self.assertEqual(winsandbox.loopback_command('S-1', False)[2], '-d')

    def test_a_folder_read_by_many_containers_is_granted_once_under_a_capability_of_its_own(self):
        done = mock.Mock(returncode=0)
        with tempfile.TemporaryDirectory() as first, tempfile.TemporaryDirectory() as second, \
                mock.patch.dict(winsandbox.READERS, clear=True), mock.patch('atexit.register'), \
                mock.patch.object(winsandbox, 'change_access', return_value=done) as change:
            one = winsandbox.read_capability(Path(first))
            other = winsandbox.read_capability(Path(second))
            self.assertEqual(winsandbox.read_capability(Path(first)), one)
        # A container holds the capabilities of its own folders, so it reaches no other.
        self.assertNotEqual(one, other)
        self.assertRegex(one, r'^S-1-15-3-1024(-\d+){8}$')
        self.assertEqual([call.args[0][-1] for call in change.call_args_list],
                         [f'*{one}:(OI)(CI)(RX)', f'*{other}:(OI)(CI)(RX)'])

    def test_only_the_names_in_the_folders_above_are_granted_once(self):
        done = mock.Mock(returncode=0)
        with tempfile.TemporaryDirectory() as top, mock.patch.dict(winsandbox.READERS, clear=True), \
                mock.patch('atexit.register'), mock.patch.object(Path, 'home', return_value=Path('/nobody')), \
                mock.patch.object(winsandbox, 'change_access', return_value=done) as change:
            first, second = Path(top).resolve() / 'one', Path(top).resolve() / 'two'
            above = winsandbox.folders_above(first)
            self.assertEqual(above[0], Path(top).resolve())
            sids = winsandbox.name_capabilities(first)
            self.assertEqual(winsandbox.name_capabilities(second), sids)
        self.assertEqual([call.args[0][1:] for call in change.call_args_list],
                         [[str(folder), '/grant', f'*{sid}:(S,RD)'] for folder, sid in zip(above, sids, strict=True)])

    def test_no_name_in_the_users_profile_is_granted(self):
        self.assertEqual(winsandbox.folders_above(Path.home() / 'src' / 'llvm'), [])

    def test_a_drive_root_or_the_home_folder_is_never_granted(self):
        with self.assertRaises(winsandbox.ContainerError):
            winsandbox.reject_broad(Path(Path.home().anchor))
        with self.assertRaises(winsandbox.ContainerError):
            winsandbox.reject_broad(Path.home())
        winsandbox.reject_broad(Path(tempfile.gettempdir()) / 'bench-scratch')

    def test_container_names_are_unique_and_valid(self):
        names = {winsandbox.new_container_name() for _ in range(5)}
        self.assertEqual(len(names), 5)
        self.assertTrue(all(name.replace('.', '').isalnum() for name in names))


class DeveloperPromptTests(unittest.TestCase):
    def test_only_what_the_prompt_set_or_changed_is_kept(self):
        before = {'PATH': r'C:\Windows', 'HOME': 'x', 'Lib': 'old'}
        output = 'HOME=x\r\nPath=C:\\VS\\bin;C:\\Windows\r\nLIB=C:\\SDK\\lib\r\nVSCMD_ARG_TGT_ARCH=x64\r\nnoise\r\n'
        # A name keeps the spelling the environment already has, so the run gets one PATH, not two.
        self.assertEqual(winsandbox.prompt_changes(before, output),
                         {'PATH': r'C:\VS\bin;C:\Windows', 'Lib': r'C:\SDK\lib', 'VSCMD_ARG_TGT_ARCH': 'x64'})

    def test_a_prompt_already_in_the_environment_is_left_alone(self):
        with mock.patch.dict(os.environ, {'VSCMD_ARG_TGT_ARCH': 'x64', 'LIB': r'C:\SDK'}), \
                mock.patch.object(subprocess, 'run') as run:
            self.assertEqual(winsandbox.developer_prompt.__wrapped__(), {})
        run.assert_not_called()


class PlatformSwitchTests(unittest.TestCase):
    def test_windows_commands_are_quoted_for_the_windows_shell(self):
        argv = ['python', 'C:\\Program Files\\x.py', '--a', 'b c']
        with mock.patch.object(sys, 'platform', 'win32'):
            line = common.join_command(argv)
            self.assertEqual(line, subprocess.list2cmdline(argv))
            self.assertEqual(common.split_command('"C:\\Program Files\\jailsp.exe" --stdio'),
                             ['C:\\Program Files\\jailsp.exe', '--stdio'])
            self.assertEqual(common.split_command('C:\\tools\\jailsp.exe'), ['C:\\tools\\jailsp.exe'])

    def test_posix_commands_still_use_shlex(self):
        with mock.patch.object(sys, 'platform', 'linux'):
            self.assertEqual(common.join_command(['a b', 'c']), "'a b' c")
            self.assertEqual(common.split_command("'a b' c"), ['a b', 'c'])

    def test_executables_get_the_platform_suffix_and_compilers_get_the_bare_name(self):
        scratch = Path('scratch')
        request = Request(scratch / 'main.jai', scratch, Mode.BUILD, (), scratch)
        with mock.patch('bench.dialects.EXE_SUFFIX', '.exe'):
            self.assertEqual(executable_file(scratch), scratch / 'program.exe')
            self.assertEqual(request.executable, scratch / 'program.exe')
            jaic = JaicDialect().invocation(Path('jaic.exe'), request)
            self.assertEqual(jaic.command[jaic.command.index('-exe') + 1], str(scratch / 'program'))
            self.assertEqual(jaic.executable, scratch / 'program.exe')

    def test_a_windows_sandboxed_line_starts_the_command_through_the_container_launcher(self):
        sandbox = Sandbox()
        with mock.patch.object(sys, 'platform', 'win32'), mock.patch('bench.winsandbox.AppContainer') as container:
            container.return_value.name = 'jacket.bench.x'
            container.return_value.capabilities = ['S-1-15-3-1024-1', 'S-1-15-3-1024-2']
            wrapped = sandbox.wrap(['tool.exe', 'main.jai'])
        self.assertIsInstance(wrapped, SandboxedCommand)
        # A launcher that knows nothing about containers still runs the command inside one.
        self.assertEqual(list(wrapped),
                         [sys.executable, '-I', str(LAUNCHER), 'jacket.bench.x', 'S-1-15-3-1024-1,S-1-15-3-1024-2', 'tool.exe',
                          'main.jai'])
        self.assertEqual(wrapped.command, ['tool.exe', 'main.jai'])
        self.assertIs(wrapped.sandbox, sandbox)

    def test_the_launcher_runs_the_command_in_the_named_container_and_passes_its_status_on(self):
        measured = mock.Mock(returncode=0xC0000005)
        with mock.patch('bench.winsandbox.container_sid_of', return_value=7) as find, \
                mock.patch('bench.winapi.security_capabilities', return_value='token') as token, \
                mock.patch('bench.winjob.run', return_value=measured) as run:
            status = contain.main(['jacket.bench.x', 'S-1-15-3-1,S-1-15-3-2', 'tool.exe', '-v'])
        token.assert_called_once_with(7, ['S-1-15-3-1', 'S-1-15-3-2'])
        find.assert_called_once_with('jacket.bench.x')
        self.assertEqual((run.call_args.args[0], run.call_args.args[-1]), (['tool.exe', '-v'], 'token'))
        self.assertEqual(status, 0xC0000005)
        # `os._exit` takes a C int: the same 32 bits, so the parent reads the status unchanged.
        self.assertEqual(contain.exit_status(status), 0xC0000005 - (1 << 32))
        self.assertEqual(contain.exit_status(3), 3)

    def test_a_copy_of_a_sandbox_has_a_container_of_its_own(self):
        sandbox = Sandbox()
        with mock.patch('bench.winsandbox.AppContainer'):
            sandbox.security()
        self.assertIsNone(dataclasses.replace(sandbox, loopback=True).container)

    def test_the_container_is_made_on_first_use_with_the_sandbox_paths_and_closed_once(self):
        sandbox = Sandbox(reads=[Path('r')], writes=[Path('w')], loopback=True)
        with mock.patch('bench.winsandbox.AppContainer') as container:
            container.return_value.security = 'token'
            self.assertEqual(sandbox.security(), 'token')
            self.assertEqual(sandbox.security(), 'token')
            container.assert_called_once_with([Path('r')], [Path('w')], True)
            sandbox.close()
            sandbox.close()
            container.return_value.close.assert_called_once_with()

    def test_the_sandbox_reports_windows_unavailability_honestly(self):
        with mock.patch.object(sys, 'platform', 'win32'), \
                mock.patch('bench.winsandbox.unavailable_reason', return_value='icacls is missing'):
            self.assertEqual(Sandbox.available(), 'icacls is missing')

    def test_temporary_folders_are_set_for_windows_programs(self):
        with tempfile.TemporaryDirectory() as folder, mock.patch.object(sys, 'platform', 'win32'):
            env = environment(Path(folder))
        self.assertEqual(env['TEMP'], env['TMP'])
        self.assertEqual(env['TEMP'], env['TMPDIR'])

    def test_a_windows_run_goes_through_the_job_object_code(self):
        fake = mock.Mock(wall=1.5, cpu=2.0, rss_mib=30.0, commit_mib=40.0, returncode=0, timed_out=False)
        with mock.patch.object(sys, 'platform', 'win32'), mock.patch('bench.winjob.run', return_value=fake) as run, \
                mock.patch('bench.winjob.open_null'):
            result = run_measured(['tool.exe'], timeout=5)
        run.assert_called_once()
        self.assertEqual((result.wall, result.cpu, result.rss_mib, result.commit_mib), (1.5, 2.0, 30.0, 40.0))
        self.assertTrue(result.ok)

    def test_a_sandboxed_windows_run_is_created_in_the_container(self):
        sandbox = mock.Mock()
        sandbox.security.return_value = 99
        sandbox.made_container.return_value.capabilities = []
        command = SandboxedCommand(['tool.exe'], sandbox)
        fake = mock.Mock(wall=1, cpu=1, rss_mib=1, commit_mib=1, returncode=0, timed_out=False)
        with mock.patch.object(sys, 'platform', 'win32'), mock.patch('bench.winjob.run', return_value=fake) as run, \
                mock.patch('bench.winjob.open_null'):
            run_measured(command, timeout=5)
        self.assertEqual(run.call_args.args[-1], 99)


class QuietOnWindowsTests(unittest.TestCase):
    def test_the_load_is_the_busy_core_count_three_times(self):
        with mock.patch.object(sys, 'platform', 'win32'), mock.patch('bench.winapi.sample_busy_cores', return_value=1.2345):
            self.assertEqual(quiet.load_average(), (1.23, 1.23, 1.23))

    def test_the_threshold_rules_judge_busy_cores_like_a_load_average(self):
        calm = {'time': 0, 'cpus': 8, 'load': [0.4] * 3, 'thermal': {'throttled': None}, 'power': 'ac',
                'free_mib': None, 'noisy': []}
        busy = {**calm, 'load': [5.0] * 3}
        limit = quiet.default_max_load(8)
        self.assertEqual(quiet.block_flags(calm, calm, limit), [])
        self.assertTrue(quiet.block_flags(calm, busy, limit))
        errors, _ = quiet.start_problems(busy, limit)
        self.assertTrue(errors)

    def test_noisy_processes_are_read_from_tasklist(self):
        text = '"cargo.exe","1","Console","1","10 K"\n"Link.exe","2","Console","1","1 K"\n"notepad.exe","3","Console","1","1 K"\n'
        self.assertEqual(quiet.parse_tasklist(text), ['cargo', 'link'])
        self.assertEqual(quiet.parse_tasklist(''), [])

    def test_the_window_purge_is_reported_as_not_done(self):
        with mock.patch.object(sys, 'platform', 'win32'):
            done, note = quiet.purge_caches()
        self.assertFalse(done)
        self.assertIn('Windows', note)


# ------------------------------------------------------------------------------------ real Windows

PYTHON = sys.executable


class JobCleanupTests(unittest.TestCase):
    def test_failed_job_configuration_closes_the_new_handle(self):
        kernel = mock.Mock()
        kernel.CreateJobObjectW.return_value = 101
        kernel.SetInformationJobObject.return_value = False
        with mock.patch.object(winjob, 'api', return_value=kernel), mock.patch.object(winapi, 'raise_last_error', side_effect=OSError('limits')):
            with self.assertRaisesRegex(OSError, 'limits'):
                winjob.Job()
        kernel.CloseHandle.assert_called_once_with(101)

    def test_failed_assignment_terminates_and_reaps_the_suspended_process(self):
        kernel = mock.Mock()
        spawned = winjob.Spawned(process=101, thread=102, pid=103)
        job = mock.Mock()
        job.assign.side_effect = OSError('assign')
        with mock.patch.object(winjob, 'api', return_value=kernel), mock.patch.object(winjob, 'Job', return_value=job), mock.patch.object(winjob, 'launch', return_value=spawned):
            with self.assertRaisesRegex(OSError, 'assign'):
                winjob.run(['child'], None, None, None, None, None, 1)
        kernel.ResumeThread.assert_not_called()
        kernel.TerminateProcess.assert_called_once_with(101, 1)
        kernel.WaitForSingleObject.assert_called_once_with(101, 10000)
        self.assertEqual(kernel.CloseHandle.call_args_list, [mock.call(102), mock.call(101)])
        job.close.assert_called_once_with()


@unittest.skipUnless(WINDOWS, 'needs Windows')
class FixedBaseImageTests(unittest.TestCase):
    def test_a_fixed_base_image_in_the_container_stops_the_run_with_the_reason(self):
        sandbox = mock.Mock()
        sandbox.security.return_value = object()
        sandbox.made_container.return_value.capabilities = []
        fixed_base = OSError(None, 'CreateProcess(tool.exe)', None, measure.ERROR_ILLEGAL_DLL_RELOCATION)
        with mock.patch('bench.winjob.run', side_effect=fixed_base):
            with self.assertRaisesRegex(measure.SandboxError, 'no relocation table.*--no-sandbox'):
                run_measured(SandboxedCommand(['tool.exe'], sandbox))

    def test_other_launch_errors_are_not_rewritten(self):
        sandbox = mock.Mock()
        sandbox.security.return_value = object()
        sandbox.made_container.return_value.capabilities = []
        with mock.patch('bench.winjob.run', side_effect=OSError(None, 'CreateProcess(x)', None, 2)):
            with self.assertRaises(OSError) as raised:
                run_measured(SandboxedCommand(['x.exe'], sandbox))
            self.assertNotIsInstance(raised.exception, measure.SandboxError)


@unittest.skipUnless(WINDOWS, 'needs Windows')
class JobObjectTests(unittest.TestCase):
    def test_structures_match_the_windows_headers(self):
        if ctypes.sizeof(ctypes.c_void_p) == 8:
            self.assertEqual(ctypes.sizeof(winapi.JOBOBJECT_EXTENDED_LIMIT_INFORMATION), 144)
            self.assertEqual(ctypes.sizeof(winapi.JOBOBJECT_BASIC_ACCOUNTING_INFORMATION), 48)
            self.assertEqual(ctypes.sizeof(winapi.PROCESS_MEMORY_COUNTERS), 72)
            self.assertEqual(ctypes.sizeof(winapi.STARTUPINFOW), 104)
            self.assertEqual(ctypes.sizeof(winapi.STARTUPINFOEXW), 112)
            self.assertEqual(ctypes.sizeof(winapi.MEMORYSTATUSEX), 64)
            self.assertEqual(ctypes.sizeof(winapi.SECURITY_CAPABILITIES), 24)
        self.assertEqual(ctypes.sizeof(winapi.FILETIME), 8)

    def test_exit_code_output_and_wall_time(self):
        run = run_measured([PYTHON, '-c', 'import sys; print("out"); print("err", file=sys.stderr); sys.exit(3)'], timeout=60)
        self.assertEqual((run.returncode, run.stdout.strip(), run.stderr.strip()), (3, 'out', 'err'))
        self.assertGreater(run.wall, 0)
        self.assertGreater(run.rss_mib, 1)
        # Peak commit and peak working set are not ordered: the working set also counts shared pages (DLLs).
        self.assertGreater(run.commit_mib, 0)

    def test_a_piped_process_answers_through_its_pipes_and_reports_its_exit(self):
        echo = 'import sys; sys.stdout.buffer.write(sys.stdin.buffer.readline().upper()); sys.stdout.flush(); sys.exit(4)'
        with tempfile.TemporaryFile() as stderr:
            process = winjob.Piped([PYTHON, '-c', echo], None, None, stderr)
            try:
                process.stdin.write(b'ping\n')
                process.stdin.flush()
                self.assertEqual(process.stdout.readline(), b'PING\n')
                self.assertEqual(process.wait(timeout=30), 4)
                self.assertEqual(process.returncode, 4)
            finally:
                process.stdin.close()
                process.stdout.close()
                process.job.terminate()
                process.job.close()
                process.close()

    def test_a_piped_process_that_keeps_running_times_out_and_dies_with_its_job(self):
        sleeper = 'import time; time.sleep(60)'
        with tempfile.TemporaryFile() as stderr:
            process = winjob.Piped([PYTHON, '-c', sleeper], None, None, stderr)
            try:
                with self.assertRaises(subprocess.TimeoutExpired):
                    process.wait(timeout=0.2)
                process.job.terminate()
                self.assertEqual(process.wait(timeout=30), 1)
            finally:
                process.stdin.close()
                process.stdout.close()
                process.job.close()
                process.close()

    def test_failed_assignment_terminates_a_real_suspended_process(self):
        kernel = winapi.api()
        real_launch = winjob.launch
        held = []

        def launch(*args, **kwargs):
            spawned = real_launch(*args, **kwargs)
            # Hold the same process object across cleanup; never reopen a possibly reused PID.
            handle = kernel.OpenProcess(winapi.PROCESS_QUERY_LIMITED_INFORMATION | 0x0001,
                                        False, spawned.pid)  # PROCESS_TERMINATE
            if not handle:
                error = ctypes.get_last_error()
                kernel.TerminateProcess(spawned.process, 1)
                kernel.WaitForSingleObject(spawned.process, 10000)
                kernel.CloseHandle(spawned.thread)
                kernel.CloseHandle(spawned.process)
                raise ctypes.WinError(error)
            held.append(handle)
            return spawned

        try:
            with tempfile.TemporaryFile() as output, winjob.open_null() as stdin:
                with mock.patch.object(winjob, 'launch', side_effect=launch), mock.patch.object(winjob.Job, 'assign', side_effect=OSError('injected assignment failure')):
                    with self.assertRaisesRegex(OSError, 'injected assignment failure'):
                        winjob.run([PYTHON, '-c', 'pass'], None, None, stdin, output, output, 1)
            self.assertEqual(len(held), 1)
            code = ctypes.c_uint32()
            self.assertTrue(kernel.GetExitCodeProcess(held[0], ctypes.byref(code)))
            self.assertNotEqual(code.value, 259, 'suspended child remains STILL_ACTIVE')
        finally:
            for handle in held:
                kernel.TerminateProcess(handle, 1)
                kernel.WaitForSingleObject(handle, 10000)
                kernel.CloseHandle(handle)

    def test_cpu_time_includes_a_child_process(self):
        child = 'import time; t=time.perf_counter()\nwhile time.perf_counter()-t < 0.6: pass'
        parent = f'import subprocess, sys; subprocess.run([sys.executable, "-c", {child!r}])'
        run = run_measured([PYTHON, '-c', parent], timeout=60)
        self.assertTrue(run.ok, run.stderr)
        self.assertGreater(run.cpu, 0.5)

    def test_a_timeout_kills_the_whole_tree(self):
        marker = tempfile.NamedTemporaryFile(delete=False)
        marker.close()
        child = f'import time; time.sleep(3); open({marker.name!r}, "w").write("survived")'
        parent = f'import subprocess, sys, time; subprocess.Popen([sys.executable, "-c", {child!r}]); time.sleep(60)'
        try:
            run = run_measured([PYTHON, '-c', parent], timeout=1)
            self.assertTrue(run.timed_out)
            self.assertLess(run.wall, 20)
            import time
            time.sleep(4)
            self.assertEqual(Path(marker.name).read_text(encoding="utf-8"), '')
        finally:
            os.unlink(marker.name)

    def test_stdin_bytes_reach_the_program(self):
        run = run_measured([PYTHON, '-c', 'import sys; print(sys.stdin.read().upper())'], stdin_bytes=b'abc', timeout=60)
        self.assertEqual(run.stdout.strip(), 'ABC')

    def test_the_environment_and_directory_are_used(self):
        with tempfile.TemporaryDirectory() as folder:
            env = {**os.environ, 'BENCH_PROBE': 'yes'}
            run = run_measured([PYTHON, '-c', 'import os; print(os.environ["BENCH_PROBE"], os.getcwd())'], cwd=Path(folder),
                               env=env, timeout=60)
            self.assertEqual(run.stdout.split()[0], 'yes')
            self.assertEqual(Path(run.stdout.split(None, 1)[1].strip()).resolve(), Path(folder).resolve())

    def test_a_missing_program_raises(self):
        with self.assertRaises(OSError):
            run_measured(['definitely-not-a-program.exe'], timeout=5)

    def test_machine_facts_and_snapshot(self):
        facts = winapi.machine_facts()
        self.assertTrue(facts['cpu'])
        self.assertGreater(facts['memory_bytes'], 0)
        snap = quiet.snapshot()
        self.assertEqual(len(snap['load']), 3)
        self.assertIn(snap['power'], ('ac', 'battery', 'unknown'))


@unittest.skipUnless(WINDOWS and not Sandbox.available(), 'needs Windows with AppContainer support')
class AppContainerTests(unittest.TestCase):
    def run_inside(self, scratch: Path, code: str, **settings):
        sandbox = Sandbox(reads=[Path(sys.base_prefix)], writes=[scratch], **settings)
        try:
            return run_measured(sandbox.wrap([PYTHON, '-c', code]), cwd=scratch, env=environment(scratch), timeout=60)
        finally:
            sandbox.close()

    def test_the_scratch_folder_is_writable_and_the_home_folder_is_not_readable(self):
        with tempfile.TemporaryDirectory() as folder:
            scratch = Path(folder)
            self.assertTrue(self.run_inside(scratch, 'open("made-here", "w").write("x")').ok)
            self.assertTrue((scratch / 'made-here').exists())
            code = f'import os; os.listdir({str(Path.home())!r})'
            self.assertFalse(self.run_inside(scratch, code).ok)

    def test_there_is_no_network(self):
        with tempfile.TemporaryDirectory() as folder:
            code = 'import socket; socket.create_connection(("example.com", 80), timeout=5)'
            self.assertFalse(self.run_inside(Path(folder), code).ok)

    def test_processes_granting_one_folder_at_once_keep_every_grant(self):
        # Test folders and sweeps run as separate processes, which share the Python install and the compiler.
        script = ('import sys, time\nfrom pathlib import Path\n'
                  'sys.path.insert(0, sys.argv[1])\nfrom bench import winsandbox\n'
                  'print("ready", flush=True)\n'
                  'while not Path(sys.argv[3]).exists():\n    time.sleep(0.005)\n'
                  'print(winsandbox.read_capability(Path(sys.argv[2])), flush=True)\nsys.stdin.read()\n')
        with tempfile.TemporaryDirectory() as folder, tempfile.TemporaryDirectory() as signal:
            for number in range(500):
                (Path(folder) / str(number)).touch()
            go = Path(signal) / 'go'
            command = [PYTHON, '-c', script, str(ROOT / 'tools'), folder, str(go)]
            granters = [subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True,
                                         encoding='utf-8') for _ in range(6)]
            try:
                for granter in granters:
                    self.assertEqual(granter.stdout.readline().strip(), 'ready')
                go.touch()
                sids = [granter.stdout.readline().strip() for granter in granters]
                listing = subprocess.run(['icacls', folder], capture_output=True, text=True, encoding='utf-8').stdout
            finally:
                for granter in granters:
                    granter.communicate(timeout=120)
        self.assertEqual([sid for sid in sids if sid not in listing], [], listing)

    def test_the_grants_are_removed_when_the_sandbox_closes(self):
        with tempfile.TemporaryDirectory() as folder:
            self.run_inside(Path(folder), 'pass')
            listing = subprocess.run(['icacls', folder], capture_output=True, text=True, encoding='utf-8').stdout
            self.assertNotIn('S-1-15-2-', listing)

    def test_a_plain_subprocess_runs_the_wrapped_line_confined(self):
        with tempfile.TemporaryDirectory() as folder:
            scratch = Path(folder)
            sandbox = Sandbox(reads=[Path(sys.base_prefix)], writes=[scratch])
            script = ('import os, sys\n'
                      f'try:\n    os.listdir({str(Path.home())!r}); seen = "read"\n'
                      'except OSError:\n    seen = "refused"\n'
                      'print(sys.stdin.read(), seen, os.environ["PROBE"]); sys.exit(3)')
            try:
                done = subprocess.run(sandbox.wrap([PYTHON, '-c', script]), cwd=scratch, input='hello',
                                      env={**environment(scratch), 'PROBE': 'env'}, capture_output=True,
                                      text=True, encoding='utf-8', timeout=60)
            finally:
                sandbox.close()
        self.assertEqual((done.returncode, done.stdout.split()), (3, ['hello', 'refused', 'env']), done.stderr)

    def test_a_folder_one_sandbox_reads_stays_closed_to_another(self):
        with tempfile.TemporaryDirectory() as theirs, tempfile.TemporaryDirectory() as folder:
            (Path(theirs) / 'file').write_text('theirs', encoding='utf-8')
            scratch = Path(folder)
            # A path named twice, as the LLVM install is among the reads of the sweep.
            reader = Sandbox(reads=[Path(sys.base_prefix), Path(theirs), Path(theirs)], writes=[scratch])
            other = Sandbox(reads=[Path(sys.base_prefix)], writes=[scratch])
            script = f'print(open({str(Path(theirs) / "file")!r}).read())'
            try:
                seen = [subprocess.run(box.wrap([PYTHON, '-c', script]), cwd=scratch, env=environment(scratch),
                                       capture_output=True, text=True, encoding='utf-8', timeout=60)
                        for box in (reader, other)]
            finally:
                reader.close()
                other.close()
        self.assertEqual(seen[0].stdout.strip(), 'theirs', seen[0].stderr)
        self.assertIn('PermissionError', seen[1].stderr)

    def test_a_sandbox_reads_the_folders_of_an_unpacked_install(self):
        with tempfile.TemporaryDirectory() as install, tempfile.TemporaryDirectory() as folder:
            packed = io.BytesIO()
            with tarfile.open(fileobj=packed, mode='w') as tar:
                bin_folder = tarfile.TarInfo('llvm/bin')
                bin_folder.type, bin_folder.mode = tarfile.DIRTYPE, 0o755
                tar.addfile(bin_folder)
                tool = tarfile.TarInfo('llvm/bin/tool')
                tool.size = 4
                tar.addfile(tool, io.BytesIO(b'tool'))
            packed.seek(0)
            with tarfile.open(fileobj=packed) as tar:
                install_pinned.extract(tar, Path(install), strip=1)
            scratch = Path(folder)
            sandbox = Sandbox(reads=[Path(sys.base_prefix), Path(install)], writes=[scratch])
            script = f'print(open({str(Path(install) / "bin" / "tool")!r}).read())'
            try:
                done = subprocess.run(sandbox.wrap([PYTHON, '-c', script]), cwd=scratch, env=environment(scratch),
                                      capture_output=True, text=True, encoding='utf-8', timeout=60)
            finally:
                sandbox.close()
        self.assertEqual(done.stdout.strip(), 'tool', done.stderr)

    def test_a_program_learns_the_long_name_of_what_it_reads(self):
        if Path.home().resolve() in ROOT.resolve().parents:
            self.skipTest('needs a checkout outside the profile, whose names a sandbox never lists')
        with tempfile.TemporaryDirectory(dir=ROOT) as install, tempfile.TemporaryDirectory() as folder:
            secret = Path(install) / 'beside'
            (Path(install) / 'llvm').mkdir()
            secret.write_text('closed', encoding='utf-8')
            scratch, tool = Path(folder), Path(install) / 'llvm' / 'a long name.txt'
            tool.write_text('tool', encoding='utf-8')
            sandbox = Sandbox(reads=[Path(sys.base_prefix), tool.parent], writes=[scratch])
            script = ('import ctypes\nlong = ctypes.create_unicode_buffer(1000)\n'
                      f'ctypes.windll.kernel32.GetLongPathNameW({str(tool)!r}, long, 1000)\nprint(long.value)\n'
                      f'open({str(secret)!r})')
            try:
                done = subprocess.run(sandbox.wrap([PYTHON, '-c', script]), cwd=scratch, env=environment(scratch),
                                      capture_output=True, text=True, encoding='utf-8', timeout=60)
            finally:
                sandbox.close()
        self.assertEqual(done.stdout.strip(), str(tool), done.stderr)
        self.assertIn('PermissionError', done.stderr)

    def test_killing_the_launcher_kills_the_command(self):
        with tempfile.TemporaryDirectory() as folder:
            scratch = Path(folder)
            sandbox = Sandbox(reads=[Path(sys.base_prefix)], writes=[scratch])
            script = 'import time\nprint("up", flush=True)\ntime.sleep(20)\nopen("outlived", "w").close()'
            try:
                process = subprocess.Popen(sandbox.wrap([PYTHON, '-c', script]), cwd=scratch,
                                           env=environment(scratch), stdout=subprocess.PIPE)
                self.assertEqual(process.stdout.readline().strip(), b'up')
                process.kill()
                # The pipe ends only once the command, which holds it too, is gone.
                self.assertEqual(process.communicate(timeout=10)[0], b'')
            finally:
                sandbox.close()
            self.assertFalse((scratch / 'outlived').exists())

    def test_a_server_in_the_container_talks_through_pipes_and_cannot_read_the_home_folder(self):
        # What `lsp_client.Client` does for a sandboxed command: the server starts in the container with
        # pipes for its streams, and its writes outside the scratch folder are refused.
        with tempfile.TemporaryDirectory() as folder:
            scratch = Path(folder)
            home = str(Path.home())
            script = ('import sys\n'
                      f'try:\n    import os; os.listdir({home!r}); seen = "read"\n'
                      'except OSError:\n    seen = "refused"\n'
                      'sys.stdout.buffer.write(sys.stdin.buffer.readline().strip() + b" " + seen.encode() + b"\\n"); sys.stdout.flush()')
            sandbox = Sandbox(reads=[Path(sys.base_prefix)], writes=[scratch])
            process = None
            try:
                with tempfile.TemporaryFile() as stderr:
                    process = winjob.Piped([PYTHON, '-c', script], scratch, environment(scratch), stderr,
                                           sandbox.security())
                    process.stdin.write(b'hello\n')
                    process.stdin.flush()
                    self.assertEqual(process.stdout.readline(), b'hello refused\n')
                    self.assertEqual(process.wait(timeout=60), 0)
            finally:
                if process:
                    process.stdin.close()
                    process.stdout.close()
                    process.job.terminate()
                    process.job.close()
                    process.close()
                sandbox.close()

    def test_the_container_process_is_measured_through_the_job(self):
        with tempfile.TemporaryDirectory() as folder:
            run = self.run_inside(Path(folder), 'import time\nt=time.perf_counter()\nwhile time.perf_counter()-t<0.4: pass')
            self.assertTrue(run.ok, run.stderr)
            self.assertGreater(run.cpu, 0.3)
            self.assertGreater(run.rss_mib, 1)


if __name__ == '__main__':
    unittest.main()
