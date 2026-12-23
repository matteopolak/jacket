"""The names and defaults that public Jai code uses for parameters of `Windows` functions.

The Windows bindings name each parameter as the header does (`dwCreationDisposition`). Public code calls some of
them by other names (`creation = OPEN_EXISTING`) and leaves out arguments that the header requires. The table in
`windows-parameters.json` lists those, one entry for each parameter:

    {"function": "CreateFileW", "parameter": "dwCreationDisposition", "name": "creation",
     "default": "OPEN_EXISTING", "sources": ["focus-editor/focus, src/files.jai:597"]}

`name` is what the parameter is written as and `default` is the value it takes when a call leaves it out; an entry
has at least one of them. Every entry cites the public Jai code that uses the name or leaves the argument out, as
`owner/repository, path:line` (`(left out)` after it marks a call that omits the argument). A parameter the Windows
metadata marks optional needs no `default`: the generator already writes `= null` for it.
"""

import json
import re
from pathlib import Path

TABLE = Path(__file__).with_name('windows-parameters.json')
CITATION = re.compile(r'[\w.-]+/[\w.-]+, [\w./-]+:\d+( \(left out\))?$')
IDENTIFIER = re.compile(r'[A-Za-z_]\w*$')


def load(path=TABLE):
    """The entries of the table at `path`, checked: each names a function and a parameter, gives a name or a
    default, and cites its sources. Raises `ValueError` naming the first entry that does not."""
    entries = json.loads(Path(path).read_text(encoding="utf-8"))
    seen = set()
    for entry in entries:
        key = (entry.get('function'), entry.get('parameter'))
        label = '/'.join(map(str, key))
        if not all(key) or key in seen:
            raise ValueError(f'{label}: needs a function and a parameter, once each')
        seen.add(key)
        if not (entry.get('name') or 'default' in entry):
            raise ValueError(f'{label}: gives neither a name nor a default')
        if 'name' in entry and not IDENTIFIER.match(entry['name']):
            raise ValueError(f'{label}: {entry["name"]!r} is not an identifier')
        if not entry.get('sources') or not all(CITATION.match(source) for source in entry['sources']):
            raise ValueError(f'{label}: every entry cites public code as `owner/repository, path:line`')
    return entries


def lines(entries):
    """The `function parameter name default` lines the generator reads, `-` for what an entry does not give."""
    return ''.join(
        f'{entry["function"]} {entry["parameter"]} {entry.get("name", "-")} {entry.get("default", "-")}\n'
        for entry in entries)
