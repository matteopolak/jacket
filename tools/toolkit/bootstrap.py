"""The statement that puts `tools/` on a script's import path (see tools/ci/check_tool_bootstrap.py)."""

import ast

STATEMENT = 'sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))'
_STATEMENT_DUMP = ast.dump(ast.parse(STATEMENT).body[0])


def is_statement(node: ast.AST) -> bool:
    """Whether `node` is that statement."""
    return isinstance(node, ast.Expr) and ast.dump(node) == _STATEMENT_DUMP
