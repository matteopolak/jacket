"""Where public Jai code needs a `Windows` parameter typed differently from what the metadata's own rule gives it.

The metadata types a parameter as an enum, and the Windows bindings follow it for every enum that is not `[Flags]`:
`SetStretchBltMode(dc, .HALFTONE)` works and `SetStretchBltMode(dc, 7)` converts, as every enum member is also an
untyped integer constant. A `[Flags]` enum stays an integer, since public code combines flags into integer variables
(`style := WS_POPUP | WS_VISIBLE`) and a variable does not convert to an enum. Two rules in `windows-types.json` adjust
this, one entry per parameter, each citing the public code that needs it as `owner/repository, path:line`:

    {"function": "BitBlt", "parameter": "rop", "type": "ROP_CODE", "sources": [...]}   a flags enum for one parameter
    {"function": "ShowWindow", "parameter": "nCmdShow", "type": "integer", "sources": [...]}   an integer, not the enum

A flags enum is used where public code names a member of it with a leading dot (`.SRCCOPY`). A parameter is an
integer where public code gives it a value of integer type (`cast(u32) OPEN_ALWAYS`, a variable). The `names` list
gives a metadata enum the name public code uses for it (`Creation_Flags` for `PROCESS_CREATION_FLAGS`). The generator
stops when the metadata has no such parameter or enum, so a table never outlives its cause.
"""

import json
import re
from pathlib import Path

TABLE = Path(__file__).with_name('windows-types.json')
CITATION = re.compile(r'[\w.-]+/[\w.-]+, [\w./-]+:\d+$')
IDENTIFIER = re.compile(r'[A-Za-z_]\w*$')


def _check_sources(label, entry):
    if not entry.get('sources') or not all(CITATION.match(source) for source in entry['sources']):
        raise ValueError(f'{label}: every entry cites public code as `owner/repository, path:line`')


def load(path=TABLE):
    """The table at `path`, checked, as `{'parameters': [...], 'names': [...]}`. Raises `ValueError` naming the first
    entry that has no function, parameter and type (`integer` or a metadata enum), lists one parameter twice, names
    something that is not an identifier, or does not cite its sources."""
    table = json.loads(Path(path).read_text(encoding="utf-8"))
    seen = set()
    for entry in table.get('parameters', []):
        key = (entry.get('function'), entry.get('parameter'))
        label = '/'.join(map(str, key))
        if not all(key) or key in seen:
            raise ValueError(f'{label}: needs a function and a parameter, once each')
        seen.add(key)
        if not IDENTIFIER.match(entry.get('type') or ''):
            raise ValueError(f'{label}: `type` must be `integer` or a metadata enum, not {entry.get("type")!r}')
        _check_sources(label, entry)
    named = set()
    for entry in table.get('names', []):
        label = str(entry.get('enum'))
        if not IDENTIFIER.match(entry.get('enum') or '') or not IDENTIFIER.match(entry.get('name') or ''):
            raise ValueError(f'{label}: `enum` and `name` must be identifiers')
        if entry['enum'] in named:
            raise ValueError(f'{label}: named twice')
        named.add(entry['enum'])
        _check_sources(label, entry)
    return {'parameters': table.get('parameters', []), 'names': table.get('names', [])}


def flag_enums(table):
    """The metadata enums that the table's parameters name, `integer` aside."""
    return {entry['type'] for entry in table['parameters'] if entry['type'] != 'integer'}


def apply(table, found, enums):
    """The parameters of the metadata types file for the metadata parameters `found` (`{function: {parameter: enum}}`)
    given the metadata `enums` (`{name: Enum}`): `{function: {parameter: enum}}`. A parameter of a plain enum stays
    unless the table makes it an integer; a parameter of a `[Flags]` enum is kept only where the table names it, and
    the table may name an enum for a parameter the metadata leaves an integer (`CreateProcessA`, whose `W` twin has
    it). Raises `ValueError` when an entry does not match the metadata."""
    listed = {(entry['function'], entry['parameter']): entry['type'] for entry in table['parameters']}
    result = {}
    for (function, parameter), wanted in listed.items():
        if wanted != 'integer':
            result.setdefault(function, {})[parameter] = wanted
    for function, parameters in found.items():
        for parameter, enum in parameters.items():
            wanted = listed.get((function, parameter))
            if wanted == 'integer' or (enums[enum].flags and wanted != enum):
                continue
            result.setdefault(function, {})[parameter] = enum
    for (function, parameter), wanted in listed.items():
        if wanted == 'integer':
            if found.get(function, {}).get(parameter) is None:
                raise ValueError(f'{function}.{parameter}: the metadata gives it no enum, so it is an integer already')
        elif wanted not in enums:
            raise ValueError(f'{function}.{parameter}: the metadata has no enum {wanted}')
    for entry in table['names']:
        if entry['enum'] not in enums:
            raise ValueError(f'{entry["enum"]}: the metadata has no such enum')
    return result


def names(table):
    """`{metadata enum: public name}` from the table."""
    return {entry['enum']: entry['name'] for entry in table['names']}
