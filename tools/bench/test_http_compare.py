import subprocess
import sys
import time
import unittest

from bench.http_compare import how_it_ended, server_pid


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


if __name__ == '__main__':
    unittest.main()
