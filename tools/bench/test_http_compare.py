import subprocess
import sys
import time
import unittest

from bench.http_compare import how_it_ended, ratio_report, server_pid


def sample(rps: int, p50: int, errors: int = 0) -> dict:
    return {'requests_per_second': rps, 'p50_ns': p50, 'p99_ns': p50 * 2, 'p999_ns': p50 * 3,
            'connect_errors': errors, 'request_errors': 0, 'connect_timeouts': 0, 'request_timeouts': 0}


def server(name: str, samples: list[dict], at_rest: list[int]) -> dict:
    return {'name': name, 'samples': {1: samples}, 'rest_kib': at_rest,
            'idle_samples': [{'before_kib': size, 'held_kib': size + 2048} for size in at_rest]}


class ServerProcessTests(unittest.TestCase):
    @unittest.skipUnless(sys.platform == 'linux', 'only bwrap stands between the runner and a server')
    def test_the_server_is_the_process_inside_its_wrappers(self):
        # A wrapper that waits for its child, as bwrap does, is not the process to measure.
        wrapper = subprocess.Popen(['sh', '-c', 'sleep 30; true'])
        self.addCleanup(wrapper.wait)
        self.addCleanup(wrapper.kill)
        deadline = time.time() + 10
        while (found := server_pid(wrapper.pid)) == wrapper.pid and time.time() < deadline:
            time.sleep(0.01)
        self.addCleanup(subprocess.run, ['kill', str(found)])

        name = subprocess.run(['ps', '-o', 'comm=', '-p', str(found)], capture_output=True, text=True,
                              encoding='utf-8').stdout.strip()

        self.assertEqual(name, 'sleep')

    def test_a_wrapper_exit_status_names_the_signal(self):
        self.assertEqual(how_it_ended(-13), 'signal 13')
        self.assertEqual(how_it_ended(141), 'signal 13')
        self.assertEqual(how_it_ended(1), 'exit status 1')


class RatioReportTests(unittest.TestCase):
    def test_ratios_are_taken_inside_each_round_and_no_time_is_printed(self):
        # The second round runs on a machine twice as slow: the ratios do not move.
        ours = server('jacket', [sample(1000, 100), sample(500, 200)], [1000, 2000])
        theirs = server('other', [sample(500, 300, errors=2), sample(250, 600)], [3000, 6000])

        text = ratio_report([ours, theirs], [1])

        self.assertIn('| requests/s, 1 connections | 1x | 0.5x (0.5 to 0.5) |', text)
        self.assertIn('| p50 latency, 1 connections | 1x | 3x (3 to 3) |', text)
        self.assertIn('| resident at rest | 1x | 3x (3 to 3) |', text)
        self.assertIn('| other | 1 | 2 | 0 | 0 |', text)
        self.assertNotRegex(text, r'\d (ns|us|ms|MiB|KiB)\b')

    def test_a_round_a_server_failed_is_left_out_of_its_ratio(self):
        ours = server('jacket', [sample(1000, 100), sample(1000, 100)], [1000, 1000])
        theirs = server('other', [{'error': 'the load generator did not finish'}, sample(250, 100)], [1000, 1000])

        text = ratio_report([ours, theirs], [1])

        self.assertIn('| requests/s, 1 connections | 1x | 0.25x |', text)

    def test_a_server_without_figures_says_why(self):
        ours = server('jacket', [sample(1000, 100)], [1000])
        theirs = {'name': 'other', 'error': 'does not build:\nerror: no'}

        text = ratio_report([ours, theirs], [1])

        self.assertIn('other does not build.', text)


if __name__ == '__main__':
    unittest.main()
