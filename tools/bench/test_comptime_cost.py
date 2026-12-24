import unittest

from bench import comptime_cost as c

# `check` calls the allocator for 30 and the interpreter for 100, of which the interpreter spends 60 itself, 10 in the
# allocator and 30 on ops; the allocator spends all its 40 in `memset`.
PROFILE = """\
events: Ir
fn=(1) <jaic::sema::Compiler>::check
1 5
cfn=(2) mi_malloc
calls=3 0
2 30
cfn=(3) <jaic::interp::Interp>::run_ops::<false>
calls=1 0
+1 100
fn=(3)
4 60
cfn=(2)
calls=1 0
* 10
cfn=(4) jaic::interp::code::build::build
calls=1 0
* 30
fn=(4)
9 30
fn=(2)
9 0
cfn=(5) memset
calls=4 0
* 40
fn=(5)
9 40
fn=(6) _start
1 7
"""


class Split(unittest.TestCase):
    def test_shared_functions_count_for_the_parts_that_call_them(self):
        parts = c.Profile(PROFILE.splitlines(keepends=True)).split()
        self.assertEqual(parts, {"front end": 35, "making ops": 30, "running ops": 70, "export": 0, "native calls": 0,
                                 "other": 7})

    def test_the_earliest_path_in_a_name_owns_it(self):
        self.assertEqual(c.owner("<jaic::program_memory::Registers>::with::<(), <jaic::interp::Interp>::exec>"),
                         "running ops")
        self.assertEqual(c.owner("<jaic::sema::code_export::Exporter>::node"), "export")
        self.assertEqual(c.owner("<jaic::interp::code::promote::Pass>::run"), "making ops")
        self.assertIsNone(c.owner("<alloc::vec::Vec<u8>>::push"))


class Report(unittest.TestCase):
    def test_shows_the_change_against_an_earlier_run(self):
        now = {"a": dict.fromkeys(("total", *c.PARTS), 90_000_000)}
        before = {"a": dict.fromkeys(("total", *c.PARTS), 100_000_000)}
        self.assertIn("| a | 90.0 (-10.0%) |", c.report(now, before))
        self.assertIn("| a | 90.0 |", c.report(now, {}))


if __name__ == "__main__":
    unittest.main()
