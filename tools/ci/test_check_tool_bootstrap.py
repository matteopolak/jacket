"""check_tool_bootstrap.py, and every tool script running with no import-path environment and from any folder."""

import os
import re
import subprocess
import sys
import tempfile
import unittest
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import check_tool_bootstrap as bootstrap
from toolkit.repo import ROOT

# Imports the script the way `python3 <script>` does, without running its `main`.
IMPORT_AS_SCRIPT = """
import os, runpy, sys
script = sys.argv[1]
sys.path[0] = os.path.dirname(script)
sys.argv = [script]
runpy.run_path(script, run_name="import_check")
"""


def clean_environment() -> dict[str, str]:
    """The caller's environment without the retired variable, which a tool must not need."""
    return {name: value for name, value in os.environ.items() if name != bootstrap.RETIRED_VARIABLE}


class Layout(unittest.TestCase):
    """A throwaway `tools/` with a `toolkit` package, a script folder and a git repository around it."""

    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        self.tools = self.root / "tools"
        (self.tools / "toolkit").mkdir(parents=True)
        (self.tools / "toolkit" / "__init__.py").write_text("VALUE = 7\n", encoding="utf-8")
        (self.tools / "ci").mkdir()
        subprocess.run(["git", "init", "-q"], cwd=self.root, check=True)

    def write(self, name: str, source: str) -> Path:
        path = self.tools / name
        path.write_text(source, encoding="utf-8")
        return path

    def analysis(self) -> bootstrap.Analysis:
        return bootstrap.Analysis(self.tools)


class Statement(Layout):
    def test_a_script_importing_a_tools_package_gets_the_statement_above_the_import(self):
        path = self.write("ci/a.py", '"""A."""\nimport json\nfrom toolkit import VALUE\n\nif __name__ == "__main__":\n    print(VALUE)\n')
        analysis = self.analysis()
        self.assertEqual(bootstrap.needing_scripts(analysis), [path])
        self.assertIsNotNone(bootstrap.script_problem(analysis, path))
        path.write_text(bootstrap.fixed_source(analysis, path), encoding="utf-8")
        self.assertIsNone(bootstrap.script_problem(self.analysis(), path))
        result = subprocess.run([sys.executable, str(path)], cwd=self.root, env=clean_environment(), text=True, capture_output=True, encoding="utf-8")
        self.assertEqual((result.returncode, result.stdout.strip()), (0, "7"), result.stderr)

    def test_the_statement_follows_the_scripts_own_imports_of_sys_and_path(self):
        path = self.write("ci/b.py", "import sys\nfrom pathlib import Path, PurePosixPath\nfrom toolkit import VALUE\n\nif __name__ == '__main__':\n    print(VALUE)\n")
        path.write_text(bootstrap.fixed_source(self.analysis(), path), encoding="utf-8")
        text = path.read_text(encoding="utf-8")
        self.assertLess(text.index("import sys"), text.index(bootstrap.STATEMENT))
        self.assertLess(text.index("from pathlib import"), text.index(bootstrap.STATEMENT))
        self.assertLess(text.index(bootstrap.STATEMENT), text.index("from toolkit"))
        result = subprocess.run([sys.executable, str(path)], cwd=self.root, env=clean_environment(), text=True, capture_output=True, encoding="utf-8")
        self.assertEqual((result.returncode, result.stdout.strip()), (0, "7"), result.stderr)

    def test_a_sibling_that_imports_tools_makes_its_script_need_the_statement(self):
        self.write("ci/helper.py", "from toolkit import VALUE\n")
        script = self.write("ci/c.py", 'import helper\n\nif __name__ == "__main__":\n    print(helper.VALUE)\n')
        self.assertEqual(bootstrap.needing_scripts(self.analysis()), [script])

    def test_a_sibling_of_the_same_name_in_another_folder_does_not_make_a_script_a_module(self):
        (self.tools / "other").mkdir()
        self.write("other/run.py", "VALUE = 1\n")
        self.write("other/user.py", 'from run import VALUE\n\nif __name__ == "__main__":\n    print(VALUE)\n')
        script = self.write("ci/run.py", "from toolkit import VALUE\n\nprint(VALUE)\n")
        self.assertEqual(bootstrap.needing_scripts(self.analysis()), [script])

    def test_scripts_and_tests_that_need_nothing_are_left_alone(self):
        self.write("ci/plain.py", 'import json\n\nif __name__ == "__main__":\n    print(json.dumps(1))\n')
        self.write("ci/test_x.py", "from toolkit import VALUE\n")
        self.assertEqual(bootstrap.needing_scripts(self.analysis()), [])

    def test_a_module_another_tool_imports_is_not_a_script(self):
        self.write("ci/module.py", "from toolkit import VALUE\n")
        script = self.write("ci/user.py", "import module\n")
        self.assertEqual(bootstrap.needing_scripts(self.analysis()), [script])

    def test_a_script_outside_tools_needs_it_too(self):
        (self.root / "benchmarks").mkdir()
        path = self.root / "benchmarks" / "run.py"
        path.write_text("from toolkit import VALUE\nprint(VALUE)\n", encoding="utf-8")
        analysis = self.analysis()
        self.assertEqual(bootstrap.needing_scripts(analysis), [path])
        path.write_text(bootstrap.fixed_source(analysis, path), encoding="utf-8")
        result = subprocess.run([sys.executable, str(path)], cwd=self.root, env=clean_environment(), text=True, capture_output=True, encoding="utf-8")
        self.assertEqual((result.returncode, result.stdout.strip()), (0, "7"), result.stderr)

    def test_the_statement_must_come_before_the_import_that_needs_it(self):
        path = self.write("ci/d.py", f'import sys\nfrom pathlib import Path\nfrom toolkit import VALUE\n{bootstrap.STATEMENT}\nif __name__ == "__main__":\n    pass\n')
        self.assertIn("before line 3", bootstrap.script_problem(self.analysis(), path))

    def test_an_import_inside_a_function_still_needs_the_statement(self):
        path = self.write("ci/e.py", "import sys\n\ndef main():\n    from toolkit import VALUE\n    return VALUE\n\nif __name__ == '__main__':\n    main()\n")
        analysis = self.analysis()
        self.assertEqual(bootstrap.needing_scripts(analysis), [path])
        path.write_text(bootstrap.fixed_source(analysis, path), encoding="utf-8")
        self.assertIsNone(bootstrap.script_problem(self.analysis(), path))


class Repository(unittest.TestCase):
    def test_every_script_that_needs_tools_on_the_path_puts_it_there(self):
        analysis = bootstrap.Analysis()
        problems = [problem for path in bootstrap.needing_scripts(analysis) if (problem := bootstrap.script_problem(analysis, path))]
        self.assertEqual(problems, [])

    def test_no_file_names_the_retired_variable(self):
        self.assertEqual(bootstrap.mentions_retired_variable(), [])

    def test_the_variable_is_never_needed_to_import_a_script(self):
        analysis = bootstrap.Analysis()
        scripts = bootstrap.needing_scripts(analysis)
        self.assertGreater(len(scripts), 100)
        with tempfile.TemporaryDirectory() as elsewhere:

            def failure(script: Path) -> str | None:
                result = subprocess.run(
                    [sys.executable, "-c", IMPORT_AS_SCRIPT, str(script)],
                    cwd=elsewhere,
                    env=clean_environment(),
                    text=True,
                    capture_output=True,
                    stdin=subprocess.DEVNULL,
                    timeout=300, encoding="utf-8",
                )
                # A script that stops itself for a missing input or a package that is not installed is fine; one
                # that cannot import something from tools/ is not.
                for name in re.findall(r"No module named '([^'.]+)", result.stderr):
                    if name in analysis.names or (script.parent / f"{name}.py").is_file():
                        return f"{script.relative_to(ROOT).as_posix()}: {result.stderr.strip().splitlines()[-1]}"
                return None

            with ThreadPoolExecutor(max_workers=min(8, os.cpu_count() or 1)) as pool:
                failures = [found for found in pool.map(failure, scripts) if found]
        self.assertEqual(failures, [])


class Running(unittest.TestCase):
    def run_script(self, *command: str) -> subprocess.CompletedProcess:
        with tempfile.TemporaryDirectory() as elsewhere:
            return subprocess.run(
                [sys.executable, *command],
                cwd=elsewhere,
                env=clean_environment(),
                text=True,
                capture_output=True,
                stdin=subprocess.DEVNULL, encoding="utf-8",
            )

    def test_a_ci_script_runs_from_another_folder(self):
        result = self.run_script(str(ROOT / "tools/ci/pins.py"), "get", "llvm")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertTrue(result.stdout.strip())

    def test_a_nested_script_runs_from_another_folder(self):
        result = self.run_script(str(ROOT / "tools/bindings/generator/generate.py"), "--help")
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_the_dev_script_runs_from_another_folder(self):
        result = self.run_script(str(ROOT / "tools/dev/dev.py"), "--help")
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_the_checker_runs_from_another_folder(self):
        result = self.run_script(str(ROOT / "tools/ci/check_tool_bootstrap.py"))
        self.assertEqual(result.returncode, 0, result.stderr)


if __name__ == "__main__":
    unittest.main()
