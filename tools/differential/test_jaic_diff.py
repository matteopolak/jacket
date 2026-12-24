import argparse
import contextlib
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest import mock


import jaigen
from differential import jaic_diff as diff
from differential import jaic_reduce as reduce


def case(cid="c"):
    return diff.Case(cid, Path("/x/main.jai"))


class NodeRequirementTests(unittest.TestCase):
    def chosen(self, backends, node):
        args = argparse.Namespace(backends=backends, wasm=None, allow_stale=True, jaic="jaic")
        with mock.patch.object(diff.subprocess, "run", side_effect=node):
            return diff.chosen_backends(args)

    def old(self, *_args, **_options):
        return subprocess.CompletedProcess([], 3, stdout="v22.24.0")

    def test_a_node_without_64_bit_wasm_stops_the_run_before_any_program(self):
        with self.assertRaises(SystemExit) as stopped:
            self.chosen("interp,wasm-native-direct", self.old)
        self.assertIn("node 24", str(stopped.exception))
        self.assertIn("v22.24.0", str(stopped.exception))

    def test_a_missing_node_is_named_with_the_version_to_install(self):
        with self.assertRaises(SystemExit) as stopped:
            self.chosen("wasm-native", FileNotFoundError("node"))
        self.assertIn("install node 24", str(stopped.exception))

    def test_backends_without_wasm64_do_not_ask_for_it(self):
        self.assertEqual(self.chosen("interp,wasm32-native", self.old), ["interp", "wasm32-native"])


class GeneratorTests(unittest.TestCase):
    def test_a_seed_always_gives_the_same_program(self):
        self.assertEqual(jaigen.generate(7), jaigen.generate(7))
        self.assertNotEqual(jaigen.generate(7), jaigen.generate(8))

    def test_programs_end_by_printing_the_checksum(self):
        for seed in range(5):
            program = jaigen.generate(seed, 0.5)
            self.assertIn("main :: () {", program)
            self.assertIn('print("checksum %\\n"', program)

    def test_size_scales_the_program(self):
        self.assertLess(len(jaigen.generate(3, 0.3)), len(jaigen.generate(3, 2.0)))

    def test_a_float_operand_the_compiler_could_fold_goes_through_a_procedure(self):
        gen = jaigen.Gen(1)

        for constant in [
            "(cast(float32) cast(float64) (-0.0))",
            "(cast(float32) (cast(s8) 0x12))",
            "cast(float64) (1.5e+10)",
            "cast(float32) (-3)",
        ]:
            self.assertEqual(gen.opaque_literal("float32", constant), f"opaque_float32({constant})")

        for variable in ["v12", "(cast(float32) v3)", "(-t5.m0)", "f_to_s32_float32(v1, -3, 4)"]:
            self.assertEqual(gen.opaque_literal("float32", variable), variable)


class VerdictTests(unittest.TestCase):
    def test_identical_results_agree(self):
        same = {b: diff.Result("exit 0", "out\n", "") for b in diff.ALL_BACKENDS}
        self.assertEqual(diff.verdict(case(), same), "agree")

    def test_different_stdout_disagrees(self):
        results = {"interp": diff.Result("exit 0", "1\n"), "native": diff.Result("exit 0", "2\n")}
        self.assertEqual(diff.verdict(case(), results), "DISAGREE")

    def test_stderr_is_compared_only_when_every_backend_exited(self):
        exited = {"interp": diff.Result("exit 0", "", "a"), "native": diff.Result("exit 0", "", "b")}
        self.assertEqual(diff.verdict(case(), exited), "DISAGREE")
        trapped = {"interp": diff.Result("runtime error", "", "runtime error: index"),
                   "native": diff.Result("runtime error", "", "")}
        self.assertEqual(diff.verdict(case(), trapped), "agree")

    def test_unsupported_backends_do_not_count(self):
        results = {"interp": diff.Result("exit 0", "x"), "wasm": diff.Result("unsupported", note="threads")}
        self.assertEqual(diff.verdict(case(), results), "skip")
        results["native"] = diff.Result("exit 0", "x")
        self.assertEqual(diff.verdict(case(), results), "agree")

    def test_a_compile_error_on_one_backend_disagrees(self):
        results = {"interp": diff.Result("exit 0"), "wasm": diff.Result("compile error")}
        self.assertEqual(diff.verdict(case(), results), "DISAGREE")
        results["interp"] = diff.Result("compile error")
        self.assertEqual(diff.verdict(case(), results), "invalid")

    def test_output_varies_cases_compare_status_only(self):
        results = {"interp": diff.Result("exit 0", "a"), "wasm": diff.Result("exit 0", "b")}
        self.assertEqual(diff.verdict(case("varies"), results), "DISAGREE")
        with mock.patch.dict(diff.OUTPUT_VARIES, {"varies": "prints the target's name"}):
            self.assertEqual(diff.verdict(case("varies"), results), "agree")

    def test_programs_that_test_for_wasm_compare_only_its_status(self):
        c = case()
        c.target_aware = True
        results = {"interp": diff.Result("exit 0", "all"), "native": diff.Result("exit 0", "all"),
                   "wasm": diff.Result("exit 0", "skipped")}
        self.assertEqual(diff.verdict(c, results), "agree")
        results["wasm"] = diff.Result("exit 1", "all")
        self.assertEqual(diff.verdict(c, results), "DISAGREE")
        results["wasm"] = diff.Result("exit 0", "all")
        results["native"] = diff.Result("exit 0", "other")
        self.assertEqual(diff.verdict(c, results), "DISAGREE")

    def test_signals_and_runtime_errors_classify_alike(self):
        self.assertEqual(diff.Runner.classify("", "", 133).status, "runtime error")
        self.assertEqual(diff.Runner.classify("", "runtime error: x", 1).status, "runtime error")
        self.assertEqual(diff.Runner.classify("", "", 3).status, "exit 3")


class InterpCompileErrorTests(unittest.TestCase):
    def run_interp(self, err):
        runner = diff.Runner("/bin/true", ["interp"], "/tmp")
        with mock.patch.object(runner, "capped", return_value=("", err, 1)):
            return runner.run_interp(case()).status

    def test_a_diagnostic_with_or_without_a_code_is_a_compile_error(self):
        self.assertEqual(self.run_interp("main.jai:3:5: error: nope\n"), "compile error")
        self.assertEqual(self.run_interp("main.jai:802:133: error[call-mismatch]: in call\n"), "compile error")

    def test_a_program_that_exits_with_one_is_not(self):
        self.assertEqual(self.run_interp("failed\n"), "exit 1")


class TimeBudgetTests(unittest.TestCase):
    def test_a_relative_keep_directory_is_made_absolute(self):
        with tempfile.TemporaryDirectory() as d, contextlib.chdir(d):
            work = diff.work_dir("kept")
            self.assertTrue(work.is_absolute())
            self.assertTrue((Path(d) / "kept").is_dir())

    def test_no_deadline_runs_every_case(self):
        run = diff.within_budget(lambda c: c * 2, None)
        self.assertEqual([run(c) for c in range(3)], [0, 2, 4])

    def test_a_case_reached_after_the_deadline_is_not_started(self):
        started = []
        run = diff.within_budget(started.append, 100.0)
        with mock.patch.object(diff.time, "monotonic", return_value=99.0):
            run("before")
        with mock.patch.object(diff.time, "monotonic", return_value=100.0):
            self.assertIsNone(run("after"))
        self.assertEqual(started, ["before"])


class SummaryTests(unittest.TestCase):
    def entry(self, cid, verdict):
        return {"id": cid, "path": f"/w/{cid}/main.jai", "verdict": verdict,
                "results": {"interp": {"status": "exit 0"}, "native": {"status": "exit 0"}}}

    def test_lists_each_divergence_with_its_reproduce_command(self):
        report = [self.entry("gen-5", "agree"), self.entry("gen-9", "DISAGREE"), self.entry("gen-7", "agree")]
        text = diff.summary_markdown(["gen:5:5"], ["interp", "native"], report, 2)
        self.assertIn("cases run: 3 (2 agree, 1 disagree", text)
        self.assertIn("seeds run: 5 to 9", text)
        self.assertIn("not started before the time budget ended: 2", text)
        self.assertIn("| gen-9 | DISAGREE | interp: exit 0, native: exit 0 | `tools/differential/jaigen.py 9` |", text)

    def test_a_features_case_names_its_own_generator(self):
        text = diff.summary_markdown(["features:7:1"], ["interp"], [self.entry("features-7", "DISAGREE")], 0)
        self.assertIn("`tools/differential/jaigen_features.py 7`", text)

    def test_a_clean_run_says_so(self):
        text = diff.summary_markdown(["gen:1:1"], ["interp"], [self.entry("gen-1", "agree")], 0)
        self.assertIn("No divergences.", text)
        self.assertNotIn("not started", text)


class ReducerTests(unittest.TestCase):
    def test_signature_groups_backends_by_result(self):
        results = {"interp": diff.Result("exit 0", "1"), "wasm": diff.Result("exit 0", "1"),
                   "native-O2": diff.Result("exit 0", "2")}
        self.assertEqual(reduce.signature(results),
                         frozenset({frozenset({"interp", "wasm"}), frozenset({"native-O2"})}))
        results["native-O2"] = diff.Result("exit 0", "1")
        self.assertIsNone(reduce.signature(results))

    def test_blocks_pair_braces(self):
        lines = ["a :: () {", "    if x {", "        y;", "    }", "}"]
        self.assertEqual(reduce.blocks(lines), [(1, 3), (0, 4)])


if __name__ == "__main__":
    unittest.main()


class RegressionCasesTests(unittest.TestCase):
    def ids(self, platform):
        with mock.patch("stdlib.stdlib_runtime.host_platform", return_value=platform):
            return {c.id for c in diff.cases("regressions", Path(tempfile.gettempdir()))}

    def test_a_program_written_for_x86_64_is_left_out_on_an_arm64_host(self):
        self.assertNotIn("compiler/lang-asm", self.ids("linux-arm64"))
        self.assertIn("compiler/lang-asm", self.ids("linux-x64"))
