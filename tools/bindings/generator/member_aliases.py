"""Members that public code uses and the headers do not declare, written into a generated record's anonymous union.

The headers name no anonymous union, so a program that wants one name for all of its overlaid members has to invent it.
`focus` writes `entry.other_flags = O_RDONLY | O_CREAT` for the flags union of `io_uring_sqe`, whose members the header
names `rw_flags`, `open_flags` and so on. Each alias is one more member of the union that holds `member`, overlaid on the
rest, and cites the public code that needs it (`owner/repository, path:line`), as `windows-types.json` does.

    add(text, ALIASES['Linux'])    # `open_flags: u32;` is followed by `other_flags: u32;` in `io_uring_sqe`'s flags union

`add` stops when the record or the member is not there, so an entry that the headers outgrew does not go unnoticed.
"""

import re
from typing import NamedTuple


class Alias(NamedTuple):
    record: str  # the struct that has the union
    member: str  # a member of the union, which finds it
    name: str  # the member written
    type: str
    source: str  # the public code that uses it


ALIASES = {
    'Linux': [
        Alias('io_uring_sqe', 'rw_flags', 'other_flags', 'u32', 'focus-editor/focus, modules/File_Async/io_uring.jai:137'),
    ],
}


def add(text, aliases):
    """`text` with each alias written as the last member of the union that holds its `member`, in its `record`.

    >>> add('R :: struct {\\n    using a: union {\\n        x: u32;\\n    };\\n}\\n', [Alias('R', 'x', 'y', 'u32', 'o/r, f:1')])
    'R :: struct {\\n    using a: union {\\n        x: u32;\\n        y: u32; // Sources: [@o/r, f:1]\\n    };\\n}\\n'
    """
    for alias in aliases:
        record = re.search(rf'^{re.escape(alias.record)} :: struct \{{\n.*?^\}}\n', text, re.MULTILINE | re.DOTALL)
        if not record:
            raise ValueError(f'{alias.record} is not declared, to write {alias.name} in')
        union = re.search(
            rf'^( +)using \w+: union \{{\n(?:\1    .*\n)*?\1    {re.escape(alias.member)}:.*\n(?:\1    .*\n)*?(\1)\}};\n',
            record.group(0),
            re.MULTILINE,
        )
        if not union:
            raise ValueError(f'{alias.record} has no union with the member {alias.member}, to write {alias.name} in')
        line = f'{union.group(1)}    {alias.name}: {alias.type}; // Sources: [@{alias.source}]\n'
        start = record.start() + union.start(2)
        text = text[:start] + line + text[start:]
    return text
