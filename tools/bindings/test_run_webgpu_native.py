import unittest
from unittest import mock

import run_webgpu_native as runner


class Attempt(unittest.TestCase):
    def test_a_pass_on_the_hosts_own_adapter_is_not_marked(self):
        with mock.patch.object(runner, "run", return_value=0) as run:
            self.assertEqual(runner.attempt(["exe"], "built", []), (0, ""))
        self.assertEqual(run.call_count, 1)

    def test_a_pass_on_the_fallback_adapter_says_so(self):
        with mock.patch.object(runner, "run", side_effect=[runner.NO_ADAPTER, 0]) as run:
            self.assertEqual(runner.attempt(["exe"], "built", []), (0, " (fallback adapter)"))
        self.assertEqual(run.call_args.args[0], ["exe", "fallback"])

    def test_no_adapter_at_all_stays_no_adapter(self):
        with mock.patch.object(runner, "run", return_value=runner.NO_ADAPTER):
            self.assertEqual(runner.attempt(["exe"], "built", []), (runner.NO_ADAPTER, ""))


if __name__ == "__main__":
    unittest.main()
