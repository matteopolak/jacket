#!/usr/bin/env python3
"""Every tool script runs from any folder with plain `python3 tools/<area>/<name>.py`: no environment setup.

A script starts with its own folder on `sys.path`, not `tools/`, so it cannot import `toolkit`, `repo_output` or
another folder's package by itself. A script in a `tools/` subfolder (or anywhere else in the repository) that needs
`tools/`, directly or through a sibling module it imports by bare name, starts with this statement, before those imports:

    sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))

It finds the checkout's `tools/` from the script's own location, whatever its depth, and puts it after the script's own
folder, so a sibling module still wins over a package of the same name. The statement needs `import sys` and
`from pathlib import Path` above it.

    python3 tools/ci/check_tool_bootstrap.py          # list scripts that lack the statement, or place it wrongly
    python3 tools/ci/check_tool_bootstrap.py --fix    # add the statement to those scripts

The check also fails on any tracked file that names the retired import-path environment variable: a tool must
not need it, and a new mention would bring it back.

Only scripts are covered: a module imported by a script runs with the script's path, and tests run through
`tools/run_tests.py`, which puts `tools/` on the path itself.
"""

import ast
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.bootstrap import STATEMENT, is_statement
from toolkit.repo import ROOT, git_files

TOOLS = ROOT / "tools"
# Spelled in two parts so this file does not itself mention it.
RETIRED_VARIABLE = "PYTHON" + "PATH"
SKIPPED_DIRS = {"node_modules", "__pycache__"}
SCANNED_SUFFIXES = {".py", ".sh", ".yml", ".yaml", ".md", ".toml", ".rs", ".jai", ".ps1", ".json", ".ts", ""}
# Files that use the variable for something else, and why.
UNRELATED_USES = {
    "tools/grpc/interop.py": "puts the generated protobuf modules on the path of the peer's own Python",
}
# Folders whose files are not ours to edit (fetched upstream sources).
UNSCANNED_PREFIXES = ("corpus/",)


def tools_names(tools: Path = TOOLS) -> set[str]:
    """What `import <name>` finds in `tools/` itself: its folders and top-level modules, minus the standard library's names."""
    names = set()
    for entry in tools.iterdir():
        if entry.name.startswith((".", "_")) or entry.name in SKIPPED_DIRS:
            continue
        if entry.is_dir() or entry.suffix == ".py":
            names.add(entry.stem if entry.suffix == ".py" else entry.name)
    return names - sys.stdlib_module_names


def top_level_nodes(tree: ast.AST):
    """Every node outside function and class bodies, so what runs when the script is loaded."""
    stack = list(ast.iter_child_nodes(tree))
    while stack:
        node = stack.pop()
        yield node
        if not isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef, ast.Lambda)):
            stack.extend(ast.iter_child_nodes(node))


def imported_names(node: ast.AST) -> list[str]:
    """The first component of each absolute module an import statement names."""
    if isinstance(node, ast.Import):
        return [alias.name.split(".")[0] for alias in node.names]
    if isinstance(node, ast.ImportFrom) and node.level == 0 and node.module:
        return [node.module.split(".")[0]]
    return []


class Analysis:
    """Which scripts need `tools/` on `sys.path`, found from their imports."""

    def __init__(self, tools: Path = TOOLS):
        self.tools = tools
        self.names = tools_names(tools)
        self.trees: dict[Path, ast.Module | None] = {}
        self.needs_cache: dict[Path, bool] = {}

    def tree(self, path: Path):
        if path not in self.trees:
            try:
                self.trees[path] = ast.parse(path.read_text(encoding="utf-8"))
            except (SyntaxError, UnicodeDecodeError, OSError):
                self.trees[path] = None
        return self.trees[path]

    def import_needs_tools(self, path: Path, name: str, seen: frozenset[Path]) -> bool:
        """Whether `import name` in `path` finds `tools/` code: a tools package or module, or a sibling that does."""
        sibling = path.parent / f"{name}.py"
        if sibling.is_file():
            return self.needs_tools(sibling, seen)
        if (path.parent / name).is_dir():
            return False
        return name in self.names

    def needs_tools(self, path: Path, seen: frozenset[Path] = frozenset()) -> bool:
        if path in seen:
            return False
        if path not in self.needs_cache:
            tree = self.tree(path)
            seen = seen | {path}
            self.needs_cache[path] = tree is not None and any(
                self.import_needs_tools(path, name, seen)
                for node in ast.walk(tree)
                for name in imported_names(node)
            )
        return self.needs_cache[path]

    def first_needing_statement(self, path: Path, tree: ast.Module) -> ast.stmt | None:
        """The first top-level statement of the script that imports something needing `tools/`."""
        for statement in tree.body:
            if any(
                self.import_needs_tools(path, name, frozenset({path}))
                for node in [statement, *top_level_nodes(statement)]
                for name in imported_names(node)
            ):
                return statement
        return None


def is_script(path: Path, tree: ast.Module, source: str, imported: frozenset[Path] = frozenset()) -> bool:
    """A file someone runs: a shebang, an `if __name__ == "__main__"` guard, or a module no other tool imports.
    Tests run through tools/run_tests.py."""
    if path.name.startswith("test_"):
        return False
    if source.startswith("#!") or path not in imported:
        return True
    return any(
        isinstance(node, ast.If)
        and isinstance(node.test, ast.Compare)
        and isinstance(node.test.left, ast.Name)
        and node.test.left.id == "__name__"
        for node in tree.body
    )


def script_paths(tools: Path = TOOLS) -> list[Path]:
    """The Python files of the repository, tracked or new, that run with their own folder as the import path: all
    but those in `tools/` itself (which is that folder) and in the vendored and fetched sources."""
    paths = []
    for name in git_files(root=tools.parent, untracked=True):
        path = tools.parent / name
        if (
            name.endswith(".py")
            and not name.startswith(UNSCANNED_PREFIXES)
            and "/vendor/" not in name
            and not SKIPPED_DIRS & set(path.parts)
            and path.parent != tools
            and path.is_file()
        ):
            paths.append(path)
    return paths


def imported_modules(analysis: Analysis, paths: list[Path]) -> frozenset[Path]:
    """The module files the non-test files among `paths` import, so a file nothing imports is a script. A bare name
    resolves beside the importing file first, then under `tools/`, as Python does for a script; a file of the same
    name in another folder is not the module."""
    found: set[Path] = set()

    def add(importer: Path, parts: list[str]) -> None:
        for base in (importer.parent, analysis.tools):
            for count in range(1, len(parts) + 1):
                found.add(base.joinpath(*parts[: count - 1], parts[count - 1] + ".py"))
                found.add(base.joinpath(*parts[:count], "__init__.py"))

    for path in paths:
        tree = analysis.tree(path)
        if tree is None or path.name.startswith("test_"):
            continue
        for node in ast.walk(tree):
            if isinstance(node, ast.Import):
                for alias in node.names:
                    add(path, alias.name.split("."))
            elif isinstance(node, ast.ImportFrom) and node.level == 0 and node.module:
                parts = node.module.split(".")
                add(path, parts)
                for alias in node.names:
                    add(path, [*parts, alias.name])
    return frozenset(found)


def needing_scripts(analysis: Analysis | None = None) -> list[Path]:
    """The scripts that need the statement."""
    analysis = analysis or Analysis()
    paths = script_paths(analysis.tools)
    imported = imported_modules(analysis, paths)
    found = []
    for path in paths:
        tree = analysis.tree(path)
        if tree is not None and is_script(path, tree, path.read_text(encoding="utf-8"), imported) and analysis.needs_tools(path):
            found.append(path)
    return found


def has_statement_before(tree: ast.Module, limit: int | None) -> bool:
    """Whether the statement is at module level, above line `limit` (or anywhere when `limit` is None)."""
    return any(is_statement(node) and (limit is None or node.lineno < limit) for node in tree.body)


def script_problem(analysis: Analysis, path: Path) -> str | None:
    tree = analysis.tree(path)
    first = analysis.first_needing_statement(path, tree)
    if has_statement_before(tree, first.lineno if first else None):
        return None
    where = f"before line {first.lineno}" if first else "at module level"
    return f"{path.relative_to(analysis.tools.parent).as_posix()}: add `{STATEMENT}` {where}; `python3 tools/ci/check_tool_bootstrap.py --fix` does it"


def mentions_retired_variable() -> list[str]:
    problems = []
    for name in git_files(untracked=True):
        path = ROOT / name
        if name in UNRELATED_USES or name.startswith(UNSCANNED_PREFIXES) or path.suffix not in SCANNED_SUFFIXES or not path.is_file():
            continue
        try:
            text = path.read_text(encoding="utf-8")
        except (UnicodeDecodeError, OSError):
            continue
        for number, line in enumerate(text.splitlines(), 1):
            if RETIRED_VARIABLE in line:
                problems.append(f"{name}:{number}: names {RETIRED_VARIABLE}; a tool runs without it (see tools/README.md)")
    return problems


def module_imports(tree: ast.Module, line_text: str) -> int | None:
    """The line of the top-level statement that is exactly `line_text`, if any."""
    for node in tree.body:
        if isinstance(node, (ast.Import, ast.ImportFrom)) and ast.unparse(node) == line_text:
            return node.lineno
    return None


def path_import_line(tree: ast.Module) -> int | None:
    """The line of the top-level `from pathlib import ..., Path, ...`, if any."""
    for node in tree.body:
        if isinstance(node, ast.ImportFrom) and node.module == "pathlib" and any(a.name == "Path" and not a.asname for a in node.names):
            return node.lineno
    return None


def fixed_source(analysis: Analysis, path: Path) -> str:
    """The script's source with the statement placed above its first import that needs `tools/`, and the
    `import sys` and `from pathlib import Path` it uses above that."""
    source = path.read_text(encoding="utf-8")
    tree = analysis.tree(path)
    lines = source.split("\n")
    first = analysis.first_needing_statement(path, tree)
    if first is not None:
        at = first.lineno - 1
    else:
        imports = [n for n in tree.body if isinstance(n, (ast.Import, ast.ImportFrom))]
        at = imports[-1].end_lineno if imports else 0
    limit = at + 1
    drop = set()
    insert = []
    for needed in ("import sys", "from pathlib import Path"):
        line = path_import_line(tree) if needed.endswith("Path") else module_imports(tree, needed)
        if line is not None and line < limit:
            continue
        if line is not None and module_imports(tree, needed) == line:
            drop.add(line - 1)  # a later plain copy of the import moves up
        insert.append(needed)
    block = [*insert, "" if insert else None, STATEMENT]
    block = [line for line in block if line is not None]
    out = lines[:at] + block + lines[at:]
    # `drop` indexes are original lines; the block went in above them when they sit below `at`.
    shift = len(block)
    removed = {index + shift if index >= at else index for index in drop}
    return "\n".join(line for index, line in enumerate(out) if index not in removed)


def main(argv: list[str] | None = None) -> int:
    fix = "--fix" in (sys.argv[1:] if argv is None else argv)
    analysis = Analysis()
    problems = []
    for path in needing_scripts(analysis):
        problem = script_problem(analysis, path)
        if problem is None:
            continue
        if fix:
            path.write_text(fixed_source(analysis, path), encoding="utf-8")
            print(f"fixed {path.relative_to(analysis.tools.parent).as_posix()}")
        else:
            problems.append(problem)
    problems += mentions_retired_variable()
    for problem in problems:
        print(problem, file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
