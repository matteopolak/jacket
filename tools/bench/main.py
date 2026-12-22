#!/usr/bin/env python3
"""One benchmark harness for the compiler, the language server, the linter and the formatter.

    python3 tools/bench/main.py compile [--compiler NAME=PATH ...] [--only TEXT] [--repeat N]
    python3 tools/bench/main.py compare --baseline OLD_JAIC --candidate NEW_JAIC [--sizes N,N] [--rounds N]
    python3 tools/bench/main.py lsp     [--server NAME=COMMAND ...]
    python3 tools/bench/main.py stress  [--workspace repo|gen-60k] [--seed N] [--steps N]
    python3 tools/bench/main.py startup [--client zed,vscode] [--entries N] [--lines N] [--tests N]
    python3 tools/bench/main.py lint
    python3 tools/bench/main.py fmt

Every subcommand writes JSON and a Markdown summary (default: target/bench/<subcommand>.{json,md}) and,
with --compare OLD.json, exits 1 when something got slower or bigger. See docs/maintainers/tools/benchmarks.md.
"""
from __future__ import annotations

import argparse
import sys

# The commands are the cmd_*.py modules of this folder.
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from bench import cmd_compare
from bench import cmd_compile
from bench import cmd_fmt
from bench import cmd_lint
from bench import cmd_lsp
from bench import cmd_startup
from bench import cmd_stress
from bench.measure import SandboxError

COMMANDS = {'compile': cmd_compile, 'compare': cmd_compare, 'lsp': cmd_lsp, 'lint': cmd_lint, 'fmt': cmd_fmt,
            'stress': cmd_stress, 'startup': cmd_startup}


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    subparsers = parser.add_subparsers(dest='command', required=True)
    for name, module in COMMANDS.items():
        sub = subparsers.add_parser(name, help=module.__doc__.splitlines()[0])
        module.add_arguments(sub)
        sub.set_defaults(handler=module.run)
    return parser


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    try:
        return args.handler(args)
    except SandboxError as error:
        print(f'error: {error}', file=sys.stderr)
        return 2


if __name__ == '__main__':
    sys.exit(main())
