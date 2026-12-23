"""The members that public Jai code uses on records of the `Windows` module and the Windows headers do not declare.

`_OVERLAPPED` holds a 64-bit file offset as two 32-bit halves, `Offset` and `OffsetHigh`, and public code writes the
whole offset as `operation_data.Offset64 = position;`. The table in `windows-members.json` lists such members, one entry
for each:

    {"record": "_OVERLAPPED", "member": "Offset64", "type": "u64", "over": "Offset",
     "sources": ["focus-editor/focus, modules/File_Async/io_completion_ports.jai:228"]}

The generator adds `member` to `record` as an integer of `type`, laid over the member `over` so both share the same
bytes, and stops when the record or `over` does not exist or the type reaches past the struct or union that holds
`over`. Every entry cites the public Jai code that uses the member, as `owner/repository, path:line`.
"""

import json
import re
from pathlib import Path

TABLE = Path(__file__).with_name('windows-members.json')
CITATION = re.compile(r'[\w.-]+/[\w.-]+, [\w./-]+:\d+$')
IDENTIFIER = re.compile(r'[A-Za-z_]\w*$')
INTEGER = re.compile(r'[us](8|16|32|64)$')


def load(path=TABLE):
    """The entries of the table at `path`, checked: each names a record, a new member, an integer type and the member
    it lies over, and cites its sources. Raises `ValueError` naming the first entry that does not."""
    entries = json.loads(Path(path).read_text(encoding="utf-8"))
    seen = set()
    for entry in entries:
        key = (entry.get('record'), entry.get('member'))
        label = '/'.join(map(str, key))
        if not all(key) or key in seen:
            raise ValueError(f'{label}: needs a record and a member, once each')
        seen.add(key)
        for field in ('record', 'member', 'over'):
            if not IDENTIFIER.match(entry.get(field) or ''):
                raise ValueError(f'{label}: `{field}` must be an identifier, not {entry.get(field)!r}')
        if entry['member'] == entry['over']:
            raise ValueError(f'{label}: a member cannot lie over itself')
        if not INTEGER.match(entry.get('type') or ''):
            raise ValueError(f'{label}: `type` must be u8 to u64 or s8 to s64, not {entry.get("type")!r}')
        if not entry.get('sources') or not all(CITATION.match(source) for source in entry['sources']):
            raise ValueError(f'{label}: every entry cites public code as `owner/repository, path:line`')
    return entries


def lines(entries):
    """The `record member type over` lines the generator reads."""
    return ''.join(f'{entry["record"]} {entry["member"]} {entry["type"]} {entry["over"]}\n' for entry in entries)
