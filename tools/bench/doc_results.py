"""Writes comparison results into the pages of `docs/extensions`, between `<!-- bench-results:NAME -->` and
`<!-- /bench-results:NAME -->`.

`library_compare.py NAME --update-docs` and `http_compare.py --update-docs` call `update_docs` after a run.
Only the lines between the two markers change; the rest of the page stays byte-identical, and writing the
same results twice gives the same file.

    from bench.doc_results import update_docs
    update_docs('json', table, caption)   # rewrites the json block, in whichever page holds it
"""
from __future__ import annotations

import datetime
import platform
import subprocess
import sys
from pathlib import Path

from toolkit.repo import ROOT

PAGES = ROOT / 'docs' / 'extensions'


def markers(name: str) -> tuple[str, str]:
    """The opening and closing marker lines of the block for comparison `name`."""
    return f'<!-- bench-results:{name} -->', f'<!-- /bench-results:{name} -->'


def replace_block(text: str, name: str, body: str) -> str:
    """`text` with the lines between the markers of `name` replaced by `body`.

    Raises ValueError when either marker is missing, appears twice, or the closing one comes first.

        replace_block('a\\n<!-- bench-results:x -->\\nold\\n<!-- /bench-results:x -->\\n', 'x', 'new')
        # 'a\\n<!-- bench-results:x -->\\nnew\\n<!-- /bench-results:x -->\\n'
    """
    opening, closing = markers(name)
    lines = text.split('\n')
    starts = [i for i, line in enumerate(lines) if line.strip() == opening]
    ends = [i for i, line in enumerate(lines) if line.strip() == closing]
    if not starts or not ends:
        missing = opening if not starts else closing
        raise ValueError(f'no `{missing}` line')
    if len(starts) > 1 or len(ends) > 1:
        raise ValueError(f'`{opening}` and `{closing}` must each appear once')
    if ends[0] < starts[0]:
        raise ValueError(f'`{closing}` comes before `{opening}`')
    return '\n'.join([*lines[:starts[0] + 1], *body.strip('\n').split('\n'), *lines[ends[0]:]])


def page_for(name: str, pages: Path = PAGES) -> Path:
    """The one page under `pages` that holds the opening marker of `name`; exits when none or several do."""
    opening, _ = markers(name)
    found = [path for path in sorted(pages.glob('*.md')) if opening in path.read_text(encoding='utf-8')]
    if len(found) != 1:
        where = ', '.join(str(p.relative_to(ROOT)) for p in found) if found else 'no page'
        sys.exit(f'--update-docs: `{opening}` must be in exactly one page of {pages.relative_to(ROOT)}, found {where}')
    return found[0]


def update_docs(name: str, table: str, caption: str, pages: Path = PAGES) -> Path:
    """Write `table` and its one-line `caption` between the markers of `name`; returns the page."""
    path = page_for(name, pages)
    text = path.read_text(encoding='utf-8')
    try:
        updated = replace_block(text, name, f'{table.strip()}\n\n{caption.strip()}')
    except ValueError as error:
        sys.exit(f'--update-docs: {path.relative_to(ROOT)}: {error}')
    if updated != text:
        path.write_text(updated, encoding='utf-8')
    return path


def machine_summary(info: dict[str, str]) -> str:
    """`Apple M2 Pro, 16 GB, macOS 15.1` from `library_compare.machine()`'s fields."""
    chip = info.get('chip') or info.get('cpu') or platform.machine()
    memory = info.get('memory')
    if sys.platform == 'darwin':
        system = f'macOS {platform.mac_ver()[0]}'
    else:
        system = f'{platform.system()} {platform.release()}'
    return ', '.join(part for part in (chip, memory, system) if part)


def commit() -> str:
    """The short commit of this checkout, with `+changes` when files that can change a result (anything
    outside `docs/`) have uncommitted edits."""
    head = subprocess.run(['git', 'rev-parse', '--short', 'HEAD'], cwd=ROOT, capture_output=True, text=True, encoding='utf-8').stdout.strip()
    dirty = subprocess.run(['git', 'status', '--porcelain', '--untracked-files=no', '--', '.', ':!docs'], cwd=ROOT,
                           capture_output=True, text=True, encoding='utf-8').stdout.strip()
    return f'{head}+changes' if dirty else head


def caption(what: str, command: str, info: dict[str, str], day: datetime.date | None = None) -> str:
    """The line under a results table: what the cells hold, the machine, the date, the commit and the command."""
    day = day or datetime.date.today()
    return f'{what} {machine_summary(info)}; {day.isoformat()}; jacket {commit()}; `{command}`.'
