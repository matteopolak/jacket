#!/usr/bin/env python3
r"""Writes the program `lsp_editor.py` works in to a folder and prints, as JSON, where an editor session would act.

The VS Code latency harness (`editors/vscode/test/latency`) opens this workspace, so it times the same program and the
same positions as `lsp_editor.py`.

  python3 tools/bench/lsp_workspace.py 25000x6 /tmp/latency-25k
"""
from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from bench.lsp_editor import BODY_LINE, CALL, LOCAL, add_probe
from bench.lsp_positions import pick_positions
from bench.lsp_workloads import GeneratedWorkspace


def prepare(spec: str, folder: Path) -> dict:
    """Writes the workspace `spec` (`LINES[xFILES]`) into `folder`; the files and positions an editor session uses."""
    lines, _, files = spec.partition('x')
    prepared = GeneratedWorkspace(spec, int(lines), int(files or 1)).prepare(folder)
    add_probe(prepared.document, prepared.watch_file)
    text = prepared.document.read_text(encoding='utf-8').split('\n')
    row = next(i for i in range(len(text) // 2, len(text)) if text[i] == BODY_LINE)
    picks = pick_positions('\n'.join(text))
    return {
        'workspace': str(prepared.workspace),
        'document': str(prepared.document),
        'other': str(prepared.watch_file) if prepared.watch_file else None,
        'bodyLine': row,
        'digitColumn': BODY_LINE.index('0'),
        'localLine': next(i for i, line in enumerate(text) if line == LOCAL),
        'callLine': next(i for i, line in enumerate(text) if line == CALL),
        'picks': picks,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split('\n\n')[0])
    parser.add_argument('workspace', metavar='LINES[xFILES]', help='total lines, and the files they are split over')
    parser.add_argument('folder', type=Path, help='where to write the program')
    args = parser.parse_args()
    args.folder.mkdir(parents=True, exist_ok=True)
    json.dump(prepare(args.workspace, args.folder), sys.stdout, indent=2)
    print()
    return 0


if __name__ == '__main__':
    sys.exit(main())
