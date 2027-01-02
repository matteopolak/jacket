import ast
import subprocess
from collections import Counter
import contextlib
import io
import json
import os
import re
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import ci_changes
from toolkit.repo import ROOT

WORKFLOWS = ROOT / ".github/workflows"


def workflow(name="ci.yml"):
    return (WORKFLOWS / name).read_text(encoding="utf-8")


def jobs_of(text):
    """The text of each job of a workflow, by its id."""
    parts = re.split(r"(?m)^  ([a-z0-9-]+):\n", text.split("\njobs:\n", 1)[1])
    return dict(zip(parts[1::2], parts[2::2]))


def push_paths(text):
    """The paths whose change starts a workflow on a push, or None when a push never starts it or any change does."""
    push = re.search(r"(?m)^  push:\n((?:    .*\n)*)", text)
    if not push or "    paths:\n" not in push[1]:
        return None
    return re.findall(r"(?m)^      - (.+)$", push[1].split("    paths:\n", 1)[1])


class Workflow(unittest.TestCase):
    def test_document_checkout_policies_select_the_main_code_job(self):
        for path in ["docs/.gitattributes", "docs/tools/.gitattributes", "docs/new/deleted/.gitattributes"]:
            with self.subTest(path=path):
                output = io.StringIO()
                with mock.patch.object(ci_changes, "changed_files", return_value=[path]), mock.patch.dict("os.environ", {"GITHUB_EVENT_NAME": "pull_request", "JOBS": "test"}, clear=True), contextlib.redirect_stdout(output):
                    ci_changes.main()
                lines = output.getvalue().splitlines()
                jobs = next(line.removeprefix("jobs=") for line in lines if line.startswith("jobs="))
                self.assertEqual(json.loads(jobs), ["test"])

    def test_toml_profiles_select_each_native_platform_once(self):
        jobs = jobs_of(workflow())

        def predicate(job, step):
            tail = jobs[job].split("- name: " + step + "\n", 1)[1]
            return re.search(r"if: (.+)", tail).group(1)

        def selected(expression, row):
            # Evaluate only literal booleans/comparisons after replacing matrix references.
            expression = expression.removeprefix("${{ ").removesuffix(" }}")
            expression = expression.replace("!cancelled()", "True").replace("always()", "True")
            # Matrix selection is checked for a run whose earlier steps succeeded.
            expression = re.sub(r"steps\.[\w-]+\.outcome == 'success'", "True", expression)
            expression = re.sub(r"startsWith\(matrix\.(\w+), '([^']*)'\)", lambda m: repr(str(row.get(m[1], "")).startswith(m[2])), expression)
            expression = re.sub(r"matrix\.(\w+)", lambda m: repr(row.get(m[1], "")), expression)
            tree = ast.parse(expression.replace("&&", "and").replace("||", "or"), mode="eval")
            allowed = (ast.Expression, ast.Constant, ast.BoolOp, ast.And, ast.Or, ast.Compare, ast.Eq)
            self.assertTrue(all(isinstance(node, allowed) for node in ast.walk(tree)))
            return eval(compile(tree, "<matrix predicate>", "eval"), {"__builtins__": {}}, {})

        native = predicate("stdlib-runtime", "Complete pinned TOML decoder and encoder conformance")
        windows = predicate("windows-stdlib", "Complete pinned TOML decoder and encoder conformance")
        wasi = predicate("stdlib-runtime", "Complete pinned TOML conformance under WASI")
        for full in (False, True):
            with self.subTest(full=full):
                rows = ci_changes.stdlib_matrix(full)
                expected = {"linux-x64", "macos-arm64"} | ({"linux-arm64", "macos-x64"} if full else set())
                self.assertEqual(Counter(row["platform"] for row in rows if selected(native, row)), Counter({platform: 1 for platform in expected}))
                self.assertEqual(Counter(row["platform"] for row in rows if selected(wasi, row)), Counter({"linux-x64": 1}))
                expected_cpu = {"x64", "arm64"} if full else {"x64"}
                self.assertEqual(Counter(row["cpu"] for row in ci_changes.windows_stdlib_matrix(full) if selected(windows, row)), Counter({cpu: 1 for cpu in expected_cpu}))


class Matching(unittest.TestCase):
    def test_globs(self):
        folder, scripts = ci_changes.compile_patterns(["nix/**"]), ci_changes.compile_patterns(["tools/nix*.py"])
        self.assertTrue(folder.match("nix/a/b.nix"))
        self.assertFalse(folder.match("stdlib/nix/b.nix"))
        self.assertTrue(scripts.match("tools/nix_check.py"))
        self.assertFalse(scripts.match("tools/nix/check.py"))

    def test_docs_only_changes_skip_code(self):
        self.assertFalse(
            ci_changes.code_changed(
                ["docs/tools/cli.md", "README.md", "docs/images/a.png"]
            )
        )
        self.assertTrue(
            ci_changes.code_changed(["docs/tools/cli.md", "tools/ci/ci_changes.py"])
        )
        # Docs that a test reads, and Markdown fixtures, count as code.
        self.assertTrue(ci_changes.code_changed(["docs/tools/jailint.md"]))
        self.assertTrue(
            ci_changes.code_changed(["stdlib/Basic/tests/fixtures/notes.md"])
        )


class JobSelection(unittest.TestCase):
    def test_a_page_only_change_runs_just_the_leg_that_runs_the_pages(self):
        self.assertTrue(ci_changes.pages_only(["docs/extensions/toml.md", "docs/tools/cli.md"]))
        self.assertFalse(ci_changes.pages_only(["docs/extensions/toml.md", "stdlib/Basic/module.jai"]))
        self.assertFalse(ci_changes.pages_only(["docs/tools/cli.md"]))
        self.assertFalse(ci_changes.pages_only(None))
        self.assertEqual(ci_changes.selected_jobs(False, pages=True), ["checks", "test"])
        self.assertEqual([leg["part"] for leg in ci_changes.pages_legs()], ["jai"])

    def test_the_full_tier_runs_every_job_of_the_fast_one_and_the_rest(self):
        self.assertEqual(ci_changes.selected_jobs(False), ci_changes.FAST)
        self.assertEqual(ci_changes.selected_jobs(True), [*ci_changes.FAST, *ci_changes.FULL_ONLY])
        self.assertEqual(len(ci_changes.JOBS), len(set(ci_changes.JOBS)))

    def test_a_change_to_prose_runs_only_the_checks(self):
        self.assertEqual(ci_changes.selected_jobs(False, code=False), ["checks"])

    def test_pull_requests_run_nothing_on_windows(self):
        jobs = ci_changes.selected_jobs(False, windows=False)
        self.assertEqual(jobs, [job for job in ci_changes.FAST if not job.startswith("windows-")])

    def test_a_manual_list_narrows_the_jobs_in_either_tier(self):
        for full in (False, True):
            self.assertEqual(ci_changes.selected_jobs(full, "nix, test"), ["test", "nix"])
            for name in ci_changes.MANUAL_ONLY:
                self.assertEqual(ci_changes.selected_jobs(full, name), [name])

    def test_a_manual_list_with_an_unknown_name_fails(self):
        with self.assertRaisesRegex(SystemExit, "no such job: stdlib-build, tset; the jobs are .*stdlib-runtime"):
            ci_changes.selected_jobs(True, "test,tset,stdlib-build")

    def test_the_intel_stdlib_legs_run_alone_or_with_the_others(self):
        every = ["linux-x64", "linux-arm64", "macos-x64"]
        for requested, platforms in [
            ("stdlib-runtime-intel", ["macos-x64"]),
            ("stdlib-runtime", every),
            ("", every),
            ("test", []),
        ]:
            with self.subTest(requested=requested):
                output = io.StringIO()
                env = {"GITHUB_EVENT_NAME": "workflow_dispatch", "JOBS": requested}
                with mock.patch.dict("os.environ", env, clear=True), contextlib.redirect_stdout(output):
                    ci_changes.main()
                values = dict(line.split("=", 1) for line in output.getvalue().splitlines())
                self.assertEqual(json.loads(values["stdlib_platforms"]), platforms)
                self.assertEqual(json.loads(values["stdlib_intel_matrix"]) != [], platforms != [])
                self.assertEqual("stdlib-runtime" in json.loads(values["jobs"]), platforms == every)

    def test_ci_yml_gates_exactly_the_listed_jobs(self):
        gated = re.findall(r"contains\(fromJSON\(needs\.changes\.outputs\.jobs\), '([a-z0-9-]+)'\)", workflow())
        # `stdlib-runtime-intel` is gated by its matrix, which main() leaves empty when it does not run.
        self.assertEqual(sorted(gated), sorted(set(ci_changes.JOBS) - {"stdlib-runtime-intel"}))


class PushBudget(unittest.TestCase):
    """What one push to `main` starts, over every workflow."""

    MACHINES = 30
    # GitHub runs at most five macOS jobs at once for the account.
    MACOS = 5
    # The workflows a push to `main` can start beside ci.yml, and their machines. A conformance suite starts only when
    # its own module or harness is edited, so a push seldom starts more than one.
    ALWAYS = {"perf-gate.yml": 1, "wiki.yml": 1}
    EDITED = {
        "http-conformance.yml": 2,
        "pg-conformance.yml": 2,
        "protobuf-conformance.yml": 1,
        "recipes.yml": 1,
        "websocket-conformance.yml": 2,
    }

    def legs(self):
        """The runner of each machine ci.yml starts in the fast tier."""
        matrices = {
            "test": ci_changes.test_matrix(False),
            "stdlib-runtime": [
                dict(leg, runner="macos-15" if leg["platform"] == "macos-arm64" else "ubuntu-24.04")
                for leg in ci_changes.stdlib_matrix(False)
            ],
            "sanitizers": ci_changes.sanitizer_matrix(False),
            "windows-native": ci_changes.windows_native_matrix(False),
            "windows-stdlib": ci_changes.windows_stdlib_matrix(False),
        }
        builds = ["ubuntu-24.04"] * len(ci_changes.stdlib_platforms(False))
        builds += [build["runner"] for build in ci_changes.windows_stdlib_builds(False)]
        single = {job: [{"runner": "ubuntu-24.04"}] for job in ci_changes.FAST if job not in matrices}
        return ["ubuntu-24.04", *builds, *(leg["runner"] for legs in (matrices | single).values() for leg in legs)]

    def test_the_jobs_without_a_matrix_are_one_machine(self):
        jobs = jobs_of(workflow())
        matrices = {"test", "stdlib-runtime", "sanitizers", "windows-native", "windows-stdlib"}
        self.assertEqual({job for job in ci_changes.FAST if "    strategy:\n" in jobs[job]}, matrices)

    def test_it_starts_at_most_thirty_machines(self):
        self.assertLessEqual(len(self.legs()) + sum(self.ALWAYS.values()) + max(self.EDITED.values()), self.MACHINES)

    def test_it_fits_the_macos_limit(self):
        self.assertLessEqual(sum(runner.startswith("macos") for runner in self.legs()), self.MACOS)

    def test_no_other_workflow_starts_on_a_push_to_main(self):
        started = set()
        for path in WORKFLOWS.glob("*.yml"):
            push = re.search(r"(?m)^  push:\n((?:    .*\n)*)", path.read_text(encoding="utf-8"))
            if push and re.search(r"\bmain\b", push[1]):
                started.add(path.name)
        self.assertEqual(started, {"ci.yml", *self.ALWAYS, *self.EDITED})

    def test_a_conformance_suite_starts_only_for_its_own_module_and_harness(self):
        own = {
            "http-conformance.yml": r"stdlib/Extensions/(Http|Io)/|tools/stdlib/io_stress\.py|.*(http|h2spec)",
            "pg-conformance.yml": r"stdlib/Extensions/Postgres/|.*(postgres|pg)",
            "protobuf-conformance.yml": r"stdlib/Extensions/Protobuf/|.*protobuf",
            "websocket-conformance.yml": r"stdlib/Extensions/WebSocket/|.*websocket",
        }
        for name, allowed in own.items():
            paths = push_paths(workflow(name))
            self.assertTrue(paths, name)
            for path in paths:
                with self.subTest(workflow=name, path=path):
                    self.assertRegex(path, f"^({allowed})")


class DirectDefaultJob(unittest.TestCase):
    def test_it_runs_on_every_platform(self):
        legs = ci_changes.direct_default_matrix()
        self.assertEqual(
            [leg["platform"] for leg in legs],
            ["linux-x64", "linux-arm64", "macos-arm64", "macos-x64", "windows-x64", "windows-arm64"],
        )
        for leg in legs:
            with self.subTest(platform=leg["platform"]):
                self.assertEqual("triple" in leg, leg["platform"].startswith("windows-"))

    def test_every_platform_blocks_and_windows_requires_cdb(self):
        job = jobs_of(workflow())["direct-default"]
        self.assertNotIn("continue-on-error", job)
        self.assertIn("JACKET_TEST_REQUIRE_DEBUGGERS", job)


class WindowsStdlib(unittest.TestCase):
    def test_the_fast_tier_builds_every_test_and_the_full_one_runs_every_mode(self):
        for full, cpus, modes in ((False, {"x64"}, "native"), (True, {"x64", "arm64"}, "native interp o2")):
            legs = ci_changes.windows_stdlib_matrix(full)
            self.assertEqual({leg["cpu"] for leg in legs}, cpus)
            self.assertEqual({leg["modes"] for leg in legs}, {modes})
            for cpu in cpus:
                mine = [leg for leg in legs if leg["cpu"] == cpu]
                with self.subTest(full=full, cpu=cpu):
                    self.assertEqual([leg["shard"] for leg in mine], ci_changes.shards(len(mine)))
                    examples = [leg["examples"] for leg in mine if leg["examples"]]
                    self.assertEqual(examples, ["native", "interp"] if full else ["native"])


class SanitizerModes(unittest.TestCase):
    def test_full_macos_modes_cover_every_existing_sweep_once(self):
        expected = Counter({
            ("O0", "corpus"): 1, ("O0", "regressions"): 1,
            ("O0", "negative"): 1, ("O0", "stdlib"): 1,
            ("O2", "corpus"): 1, ("O2", "regressions"): 1,
            ("O2", "stdlib"): 1,
        })
        legs = [leg for leg in ci_changes.sanitizer_matrix(True) if leg["runner"] == "macos-15"]
        self.assertEqual(
            [(leg["mode"], leg["shard"]) for leg in legs],
            [("O0", "1/2"), ("O0", "2/2"), ("O2", "1/1")],
        )
        # Each shard of a mode covers its share of every suite, so the shares add up to one run.
        actual = Counter()
        for leg in legs:
            mode = leg["mode"]
            share = 1 / int(leg["shard"].split("/")[1])
            for suite in ["corpus", "regressions", "stdlib", *(["negative"] if mode == "O0" else [])]:
                actual[mode, suite] += share
        self.assertEqual(actual, expected)

    def test_the_fast_tier_runs_the_sweep_in_one_linux_job(self):
        self.assertEqual(ci_changes.sanitizer_matrix(False), [{"runner": "ubuntu-24.04", "shard": "1/1"}])
        legs = [leg for leg in ci_changes.sanitizer_matrix(True) if leg["runner"] == "ubuntu-24.04"]
        self.assertEqual([leg["shard"] for leg in legs], ci_changes.shards(4))

    def test_workflow_modes_keep_commands_limits_and_unique_names(self):
        text = workflow()
        job = text[text.index("\n  sanitizers:\n"):text.index("\n  clipboard-linux:\n")]
        self.assertIn("timeout-minutes: 45", job)
        self.assertIn("${{ matrix.mode && format(', {0}', matrix.mode) || '' }}", job)
        steps = {}
        for block in job.split("      - name: ")[1:]:
            steps[block.splitlines()[0]] = block
        for mode, opposite in [("O0", "O2"), ("O2", "O0")]:
            corpus = steps[f"Corpus and compiler tests under ASan and UBSan (-{mode})"]
            stdlib = steps[f"Stdlib module tests under ASan and UBSan (-{mode})"]
            self.assertIn(f"matrix.mode != '{opposite}'", corpus)
            self.assertIn(f"matrix.mode != '{opposite}'", stdlib)
            command = "python3 tools/differential/jaic_sweep.py --jaic target/debug/jaic --jobs 4 --timeout 300 "
            command += f"--opt {mode} --headless --sanitize address,undefined --shard "
            command += "${{ matrix.shard }} corpus regressions" + (" negative" if mode == "O0" else "")
            self.assertEqual(corpus.split("        run: ", 1)[1].splitlines()[0], command)
            self.assertEqual(stdlib.split("        run: ", 1)[1].splitlines()[0], f"tools/ci/stdlib_jacket_sanitize.sh {mode} " + "${{ matrix.shard }}")
            self.assertIn("always() && !cancelled() && steps.build-jaic.outcome == 'success'", stdlib)
            self.assertIn("needs.changes.outputs.full == 'true'", stdlib)
            if mode == "O2":
                self.assertIn("needs.changes.outputs.full == 'true'", corpus)


class Tiers(unittest.TestCase):
    # GitHub runs at most five macOS jobs at once for the repository.
    MACOS = ("macos-15", "macos-15-intel")

    def test_every_shard_set_is_complete(self):
        for full in (False, True):
            legs = ci_changes.test_matrix(full)
            groups = {}
            for leg in legs:
                groups.setdefault((leg["runner"], leg["part"]), []).append(leg["shard"])
            for (runner, part), got in groups.items():
                with self.subTest(full=full, runner=runner, part=part):
                    self.assertEqual(got, ci_changes.shards(len(got)))

    def test_a_mac_checks_only_what_a_mac_alone_can(self):
        for runner in self.MACOS:
            legs = [row for row in ci_changes.test_matrix(True) if row["runner"] == runner]
            with self.subTest(runner=runner):
                *rust, checks = legs
                self.assertEqual({row["part"] for row in rust}, {"rust"})
                self.assertEqual({row["parts"] for row in rust}, {",rust,"})
                self.assertEqual([row["shard"] for row in rust], ci_changes.shards(2 if "intel" in runner else 1))
                self.assertEqual({row["expr"] for row in rust}, {ci_changes.NOT_WASM})
                self.assertEqual((checks["part"], checks["parts"], checks["shard"]), ("checks", ",targets,diff,", "1/1"))
                self.assertEqual({row["timeout"] for row in legs}, {150})

    def test_each_target_share_is_complete_and_unique(self):
        for full in (False, True):
            groups = {}
            for row in ci_changes.test_matrix(full):
                if ",targets," in row["parts"]:
                    groups.setdefault(row["runner"], []).append(row["shard"])
            for runner, shares in groups.items():
                with self.subTest(full=full, runner=runner):
                    self.assertEqual(Counter(shares), Counter(ci_changes.shards(len(shares))))

    def test_a_check_that_reads_no_host_runs_where_it_says_something_new(self):
        text = workflow()
        job = text[text.index("\n  test:\n"):text.index("\n  editors:\n")]

        def step(name):
            return job[job.index(f"- name: {name}\n"):].split("\n      - name: ")[0]

        # The CPU is named for every target: Linux x64 says it all, but what compile-time code calls on a Mac.
        targets = step("Stdlib type-checks and Objective-C selectors")
        self.assertIn("matrix.runner != 'ubuntu-24.04-arm'", targets)
        self.assertIn("JACKET_STDLIB_TARGETS_OS: ${{ runner.os == 'macOS' && 'macos' || '' }}", targets)
        self.assertIn('[[ "$JACKET_STDLIB_TARGETS_PART" == 1/* ]] && objc=(--test objc_selectors)', targets)
        # Tests and doc examples are checked for the host's CPU: one Linux run of each.
        everywhere = step("Stdlib tests and doc examples type-check for every OS")
        self.assertIn("runner.os == 'Linux'", everywhere)
        self.assertIn("needs.changes.outputs.full == 'true'", everywhere)
        legs = ci_changes.test_matrix(True)
        lint = {(leg["runner"], leg["part"]) for leg in legs if ",lint" in leg["parts"]}
        self.assertEqual(lint, {("ubuntu-24.04", "lint"), ("ubuntu-24.04", "lint-windows"),
                                ("ubuntu-24.04", "lint-macos"), ("ubuntu-24.04-arm", "lint"),
                                ("ubuntu-24.04-arm", "lint-macos")})

    def test_one_linux_x64_leg_runs_the_language_server_budgets(self):
        for full in (False, True):
            legs = [row for row in ci_changes.test_matrix(full) if row.get("lsp_budgets")]
            self.assertEqual([(row["runner"], row["part"]) for row in legs], [("ubuntu-24.04", "targets")], full)
        text = workflow()
        for step in ("Language server scale budget", "Language server editor session budget"):
            condition = text.split(f"- name: {step}\n")[1].split("if: ")[1].split("\n")[0]
            self.assertIn("matrix.lsp_budgets", condition, step)

    def test_the_fast_tier_runs_one_stdlib_job_on_macos_with_the_platform_modules(self):
        legs = [leg for leg in ci_changes.stdlib_matrix(False) if leg["platform"].startswith("macos")]
        self.assertEqual(len(legs), 1)
        self.assertTrue(legs[0]["platform_only"])
        self.assertEqual(legs[0]["jacket_test"], "all")
        self.assertIn("native", legs[0]["modes"])
        for leg in ci_changes.stdlib_matrix(True):
            self.assertFalse(leg.get("platform_only"), leg)

    def test_the_compiler_is_built_once_for_each_linux_stdlib_platform(self):
        for full in (False, True):
            with self.subTest(full=full):
                self.assertEqual(
                    sorted(ci_changes.stdlib_platforms(full)),
                    sorted({leg["platform"] for leg in ci_changes.stdlib_matrix(full) if leg["platform"] != "macos-arm64"}),
                )
        text = workflow()
        runtime = text[text.index("\n  stdlib-runtime:\n"):text.index("\n  images-ui-intel:\n")]
        # No Linux or arm64 leg waits for another platform's build. Intel legs, which cannot build in time, do.
        intel = text[text.index("\n  stdlib-runtime-intel:\n"):text.index("\n  images-ui-intel:\n")]
        self.assertIn("needs: [changes, stdlib-build]\n", intel)
        self.assertIn("steps: *stdlib-runtime-steps\n", intel)
        self.assertIn("steps: &stdlib-runtime-steps\n", runtime)
        self.assertIn('"$RUNNER_ARCH" != X64', runtime)
        self.assertIn("needs: changes\n", runtime)
        self.assertIn('--job "stdlib compiler build (${{ matrix.platform }})"', runtime)
        self.assertIn("bash tools/ci/build_stdlib_compiler.sh", runtime)
        self.assertNotIn("cargo build", runtime)

    def test_each_mac_runs_few_long_jobs_in_the_full_tier(self):
        tests = ci_changes.test_matrix(True)
        stdlib = ci_changes.stdlib_matrix(True)
        for runner in self.MACOS:
            legs = [leg for leg in tests if leg["runner"] == runner]
            self.assertEqual([leg["part"] for leg in legs], ["rust"] * (2 if "intel" in runner else 1) + ["checks"])
            self.assertEqual(
                {leg["parts"] for leg in legs}, {",rust,", ",targets,diff,"}
            )
        macos = [leg for leg in tests if leg["runner"] in self.MACOS]
        macos += [leg for leg in stdlib if leg["platform"].startswith("macos")]
        self.assertEqual(len(macos), 10)
        for leg in macos:
            self.assertGreaterEqual(leg["timeout"], 120, leg)

    def test_full_intel_work_splits_jacket_test_between_two_of_its_three_jobs(self):
        legs = [
            row
            for row in ci_changes.stdlib_matrix(True)
            if row["platform"] == "macos-x64"
        ]
        self.assertEqual(len(legs), 3)
        self.assertEqual(sorted(row["jacket_test"] for row in legs if row.get("jacket_test")), ["time:1/2", "time:2/2"])
        # The second share runs nothing else, so no step keyed on a suite or a mode runs twice.
        other = next(row for row in legs if row.get("jacket_test") == "time:2/2")
        self.assertFalse(other.get("suites") or other.get("modes"), other)
        catalogue = next(row for row in legs if row["shard"] == "1/1")
        runtime = next(row for row in legs if row["shard"] == "suites")
        self.assertEqual(
            set(catalogue.get("suites", "").split()), {"tooling"}
        )
        self.assertEqual(
            set(runtime["suites"].split()), {"portable", "platform", "audio", "window"}
        )
        self.assertEqual(
            Counter(suite for row in legs for suite in row.get("suites", "").split()),
            Counter(
                {
                    suite: 1
                    for suite in (
                        "portable",
                        "platform",
                        "audio",
                        "window",
                        "tooling",
                    )
                }
            ),
        )
        self.assertEqual((catalogue["modes"], catalogue["o2"]), ("interp,native", True))
        self.assertEqual(runtime["jacket_test"], "time:1/2")
        self.assertEqual([row["timeout"] for row in legs], [150, 150, 150])

    def test_every_test_leg_names_its_parts_with_delimiters(self):
        for full in (False, True):
            for leg in ci_changes.test_matrix(full):
                with self.subTest(leg=leg):
                    self.assertTrue(
                        leg["parts"].startswith(",") and leg["parts"].endswith(",")
                    )
                    # `checks` is the one leg that merges parts under a name of its own.
                    self.assertTrue(
                        f",{leg['part']}," in leg["parts"] or leg["part"] == "checks"
                    )

    def test_the_cross_target_stdlib_runs_only_in_the_full_tier(self):
        parts = {leg["part"] for leg in ci_changes.test_matrix(False)}
        self.assertFalse(parts & {"wasm32", "i686", "cross"})
        text = workflow()
        job = text[text.index("\n  test:\n") : text.index("\n  editors:\n")]
        self.assertEqual(job.count("contains(matrix.parts, ',i686,')"), 3)
        self.assertEqual(job.count("contains(matrix.parts, ',cross,')"), 4)
        self.assertEqual(job.count("contains(matrix.parts, ',wasm32,')"), 1)

    def test_the_test_job_selects_steps_by_parts(self):
        text = workflow()
        job = text[text.index("\n  test:\n") : text.index("\n  editors:\n")]
        self.assertNotIn("matrix.part ==", job)
        self.assertIn("contains(matrix.parts, ',rust,')", job)

    def test_the_full_tier_covers_every_platform(self):
        runners = {leg["runner"] for leg in ci_changes.test_matrix(True)}
        self.assertEqual(
            runners, {"ubuntu-24.04", "ubuntu-24.04-arm", "macos-15", "macos-15-intel"}
        )
        platforms = {leg["platform"] for leg in ci_changes.stdlib_matrix(True)}
        self.assertEqual(
            platforms, {"linux-x64", "linux-arm64", "macos-arm64", "macos-x64"}
        )

    def test_the_compiler_suites_run_on_windows_x64_in_the_full_tier(self):
        def legs(full):
            return {(leg["cpu"], leg["part"]) for leg in ci_changes.windows_native_matrix(full)}

        self.assertEqual({leg for leg in legs(False) if leg[1] == "suites"}, set())
        self.assertEqual({leg for leg in legs(True) if leg[1] == "suites"}, {("x64", "suites")})
        text = workflow()
        job = text[text.index("\n  windows-native:\n") : text.index("\n  windows-stdlib-build:\n")]
        for command in ("-p jaic --test '*'", "-p jaic-llvm", "--test integration windows_exports"):
            self.assertIn(command, job)

    def test_the_language_server_tests_run_on_windows_x64_in_the_full_tier(self):
        def legs(full):
            return {leg["cpu"] for leg in ci_changes.windows_native_matrix(full) if leg["part"] == "language-server"}

        self.assertEqual((legs(False), legs(True)), (set(), {"x64"}))
        text = workflow()
        job = text[text.index("\n  windows-native:\n") : text.index("\n  windows-stdlib-build:\n")]
        self.assertIn("-p jai-language-server -p test-support --features test-support/lsp", job)

    def test_compiler_legs_are_named_by_platform_like_the_other_jobs(self):
        names = {
            "ubuntu-24.04": "linux-x64",
            "ubuntu-24.04-arm": "linux-arm64",
            "macos-15": "macos-arm64",
            "macos-15-intel": "macos-x64",
        }
        for full in (False, True):
            for leg in ci_changes.test_matrix(full):
                self.assertEqual(leg["platform"], names[leg["runner"]])
        text = workflow()
        self.assertIn("name: compiler (${{ matrix.platform }}, ", text)

    def test_the_smoke_jobs_fetch_their_projects_without_a_cache_entry(self):
        # Three entries of 600 MB pushed the Rust and apt caches out of the repository's 10 GB, to
        # save under a minute of fetching (the fetch takes about a minute with none).
        text = workflow()
        self.assertNotIn("job: smoke", text)

    def test_the_windows_stdlib_compiler_is_built_by_one_cargo_command(self):
        # Two commands resolve the shared crates' features apart, so the second compiled `jaic` and
        # its crates again, about five minutes that every `windows-stdlib` leg waited for.
        text = workflow()
        job = text.split("\n  windows-stdlib-build:\n")[1].split("\n  windows-stdlib:\n")[0]
        self.assertEqual(job.count("cargo build"), 1)

    def test_a_new_push_to_a_probe_branch_cancels_the_run_before_it(self):
        # A `tmp/win-probe-*` branch pushed again left the earlier runs holding Windows runners.
        text = workflow("windows-probe.yml")
        group = "windows-probe-${{ github.event_name == 'push' && github.ref || github.run_id }}"
        self.assertIn(f"\nconcurrency:\n  group: {group}\n  cancel-in-progress: true\n", text)

    def test_host_independent_work_runs_on_linux_x64_only(self):
        legs = ci_changes.test_matrix(True)
        for part in ("jai", "portability", "lint-windows", "wasm32", "i686", "cross"):
            self.assertEqual(
                {leg["runner"] for leg in legs if leg["part"] == part}, {"ubuntu-24.04"}
            )
        self.assertEqual(
            {leg["runner"] for leg in legs if leg["part"] == "split"},
            {"ubuntu-24.04-arm"},
        )
        for leg in legs:
            if leg["part"] == "rust" and leg["runner"] != "ubuntu-24.04":
                self.assertIn("not test(wasm_target)", leg["expr"])
        for leg in ci_changes.test_matrix(False):
            if leg["runner"] != "ubuntu-24.04":
                self.assertIn("not test(wasm_target)", leg["expr"])

    def test_webassembly_runs_on_linux_x64_only(self):
        for full in (False, True):
            for leg in ci_changes.stdlib_matrix(full):
                with self.subTest(full=full, leg=leg):
                    self.assertEqual(
                        "wasm-" in leg.get("modes", ""),
                        leg["platform"] == "linux-x64" and "modes" in leg,
                    )
                    self.assertEqual(
                        bool(leg.get("wasm")),
                        leg["platform"] == "linux-x64" and "jacket_test" in leg,
                    )

    def test_coverage_and_the_gltf_samples_have_one_leg_in_the_full_tier(self):
        for key in ("coverage", "gltf_samples"):
            for full, expected in ((False, []), (True, [("linux-x64", "suites")])):
                with self.subTest(key=key, full=full):
                    legs = [leg for leg in ci_changes.stdlib_matrix(full) if leg.get(key)]
                    self.assertEqual([(leg["platform"], leg["shard"]) for leg in legs], expected)

    def test_each_platform_runs_every_producer_suite_once(self):
        for full in (False, True):
            suites = {}
            for leg in ci_changes.stdlib_matrix(full):
                for suite in leg.get("suites", "").split():
                    suites.setdefault((leg["platform"], suite), []).append(leg.get("tooling_part", "1/1"))
            for (platform, suite), parts in suites.items():
                with self.subTest(full=full, platform=platform, suite=suite):
                    self.assertEqual(parts, ci_changes.shards(len(parts)))

    def test_jacket_test_is_divided_once_per_platform(self):
        for full in (False, True):
            legs = ci_changes.stdlib_matrix(full)
            for platform in {leg["platform"] for leg in legs}:
                with self.subTest(full=full, platform=platform):
                    shares = [
                        leg["jacket_test"]
                        for leg in legs
                        if leg["platform"] == platform and leg.get("jacket_test")
                    ]
                    if shares == ["all"]:
                        continue
                    parts = [share.removeprefix("time:").split("/") for share in shares]
                    self.assertTrue(all(share.startswith("time:") for share in shares))
                    denominators = {int(n) for _, n in parts}
                    self.assertEqual(len(denominators), 1)
                    count = denominators.pop()
                    numerators = [int(k) for k, _ in parts]
                    self.assertEqual(sorted(numerators), list(range(1, count + 1)))
                    self.assertEqual(len(numerators), len(set(numerators)))


class StdlibNarrowing(unittest.TestCase):
    PR = {"GITHUB_EVENT_NAME": "pull_request"}

    def narrowed(self, files, env=None):
        return ci_changes.stdlib_changed(files, env or self.PR)

    def test_module_sources_and_golden_tests_narrow(self):
        files = ["stdlib/Sort/module.jai", "stdlib/Sort/tests/a.jai"]
        self.assertEqual(json.loads(self.narrowed(files)), files)

    def test_anything_else_runs_everything(self):
        for other in [
            "crates/jaic/src/lib.rs",
            ".github/workflows/ci.yml",
            "stdlib/Sort/native.c",
            "jacket.toml",
            "tools/ci/select_tests.py",
        ]:
            with self.subTest(other=other):
                self.assertEqual(self.narrowed(["stdlib/Sort/module.jai", other]), "")

    def test_main_and_staging_pushes_run_everything(self):
        for ref in ["refs/heads/main", "refs/heads/staging"]:
            env = {"GITHUB_EVENT_NAME": "push", "GITHUB_REF": ref}
            self.assertEqual(self.narrowed(["stdlib/Sort/module.jai"], env), "")

    def test_a_branch_push_narrows(self):
        env = {"GITHUB_EVENT_NAME": "push", "GITHUB_REF": "refs/heads/topic"}
        self.assertNotEqual(self.narrowed(["stdlib/Sort/module.jai"], env), "")

    def test_scheduled_manual_and_undiffable_runs_run_everything(self):
        for event in ["schedule", "workflow_dispatch", ""]:
            env = {"GITHUB_EVENT_NAME": event}
            self.assertEqual(self.narrowed(["stdlib/Sort/module.jai"], env), "")
        self.assertEqual(self.narrowed(None), "")
        self.assertEqual(self.narrowed([]), "")

    def test_a_large_change_runs_everything(self):
        files = [f"stdlib/M{k}/module.jai" for k in range(101)]
        self.assertEqual(self.narrowed(files), "")


class PushBaseTests(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.git("init", "-q")
        self.commits = []
        for name in ("a", "b", "c"):
            Path(self.dir.name, name).write_text(name, encoding="utf-8")
            self.git("add", name)
            self.git("-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false", "commit", "-q", "-m", name)
            self.commits.append(self.git("rev-parse", "HEAD").strip())

    def git(self, *args):
        return subprocess.run(["git", *args], cwd=self.dir.name, check=True, capture_output=True, text=True, encoding="utf-8").stdout

    def files(self, tested, before):
        env = {"GITHUB_EVENT_NAME": "push", "TESTED_SHA": tested, "EVENT_BEFORE": before, "SHA": self.commits[2]}
        cwd = Path.cwd()
        try:
            os.chdir(self.dir.name)
            return sorted(ci_changes.changed_files(env))
        finally:
            os.chdir(cwd)

    def test_a_cancelled_push_is_diffed_from_the_last_tested_commit(self):
        a, b, _ = self.commits
        self.assertEqual(self.files(a, b), ["b", "c"])

    def test_a_tested_commit_off_the_branch_falls_back_to_the_previous_push(self):
        _, b, _ = self.commits
        self.assertEqual(self.files("1" * 40, b), ["c"])

    def test_no_tested_commit_diffs_from_the_previous_push(self):
        _, b, _ = self.commits
        self.assertEqual(self.files("", b), ["c"])

if __name__ == "__main__":
    unittest.main()
