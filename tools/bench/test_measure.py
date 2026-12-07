import doctest
import sys
import unittest

from bench import measure


class MeasureTests(unittest.TestCase):
    def test_doctests(self):
        failures, _ = doctest.testmod(measure)
        self.assertEqual(failures, 0)

    def test_exit_status_and_output_pass_through(self):
        run = measure.run_measured([sys.executable, '-c', 'import sys; print("hi"); sys.exit(3)'])
        self.assertEqual((run.returncode, run.stdout.strip()), (3, 'hi'))

    @unittest.skipUnless(sys.platform.startswith('linux'), 'Linux counts the parent in a forked child')
    def test_a_small_program_is_not_charged_with_the_harness_size(self):
        harness = bytearray(300 * 2**20)
        for at in range(0, len(harness), 4096):
            harness[at] = 1
        run = measure.run_measured(['/bin/true'])
        self.assertLess(run.rss_mib, 50)


if __name__ == '__main__':
    unittest.main()
