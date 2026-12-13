import subprocess
import tempfile
import unittest
from pathlib import Path

import fetch_upstreams
from fetch_upstreams import Backoff, git_network, read_blobs


class Clock:
    def __init__(self):
        self.now = 0.0
        self.slept = []

    def time(self):
        return self.now

    def sleep(self, seconds):
        self.slept.append(seconds)
        self.now += seconds


def completed(code, err=""):
    return subprocess.CompletedProcess([], code, b"out", err.encode())


class GitNetworkTests(unittest.TestCase):
    def setUp(self):
        self.clock = Clock()
        self.backoff = Backoff(self.clock.time, self.clock.sleep)

    def run_with(self, results):
        calls = iter(results)
        return git_network(["git", "x"], self.backoff, run=lambda *a, **k: next(calls))

    def test_a_rate_limit_is_waited_out_with_doubling_delays(self):
        result = self.run_with([completed(128, "HTTP 429"), completed(128, "429 Too Many Requests"), completed(0)])
        self.assertEqual(result.returncode, 0)
        self.assertEqual(self.clock.slept, [5.0, 10.0])

    def test_the_delay_the_server_names_wins(self):
        self.run_with([completed(128, "error: 429\nRetry-After: 42"), completed(0)])
        self.assertEqual(self.clock.slept, [42.0])

    def test_one_workers_rate_limit_slows_the_others(self):
        self.run_with([completed(128, "HTTP 429"), completed(0)])
        self.backoff.slow_down(30)
        self.clock.slept.clear()
        self.backoff.wait()
        self.assertEqual(self.clock.slept, [30.0])

    def test_waiting_is_bounded(self):
        with self.assertRaises(subprocess.CalledProcessError):
            git_network(["git", "x"], self.backoff, run=lambda *a, **k: completed(128, "HTTP 429"))
        self.assertGreaterEqual(sum(self.clock.slept), fetch_upstreams.RETRY_TOTAL_WAIT)
        self.assertLess(sum(self.clock.slept), fetch_upstreams.RETRY_TOTAL_WAIT + fetch_upstreams.RETRY_MAX_WAIT)

    def test_other_errors_fail_at_once(self):
        with self.assertRaises(subprocess.CalledProcessError):
            self.run_with([completed(128, "fatal: repository not found")])
        self.assertEqual(self.clock.slept, [])

    def test_a_failure_says_what_git_said(self):
        with self.assertRaises(subprocess.CalledProcessError) as raised:
            self.run_with([completed(128, "fatal: Unable to create 'shallow.lock'")])
        self.assertIn("Unable to create 'shallow.lock'", str(raised.exception))


class ReadBlobsTests(unittest.TestCase):
    def test_contents_come_from_the_cache_in_order(self):
        with tempfile.TemporaryDirectory() as folder:
            repo = Path(folder)
            subprocess.run(["git", "init", "--bare", "-q", str(repo)], check=True)
            ids = []
            for data in (b"one\n", b"", b"\x00binary\n" * 1000):
                ids.append(
                    subprocess.run(
                        ["git", "--git-dir", str(repo), "hash-object", "-w", "--stdin"],
                        input=data, capture_output=True, check=True,
                    ).stdout.decode().strip()
                )
            self.assertEqual(list(read_blobs(repo, ids)), [b"one\n", b"", b"\x00binary\n" * 1000])
            with self.assertRaises(ValueError):
                list(read_blobs(repo, ["0" * 40]))


if __name__ == "__main__":
    unittest.main()
