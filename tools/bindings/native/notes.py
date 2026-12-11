"""Notes that jailint reads, written after the foreign declaration of a generated function.

jailint finds out that a call writes to standard output, or that a function returns a standard handle, from a note on the
bodiless declaration (docs/tools/jailint.md). The headers carry no such note, so `NOTES` lists them, for each module and
function:

    NOTES['Windows']['WriteFile']   # '@WritesOutput(0)': the first argument is the handle written to

`add` writes each note after the `#foreign` declaration of its function and stops when the module has no such function, so
a table that names a function the headers do not declare does not go unnoticed.

    add(text, NOTES['Windows'])     # `WriteFile :: (...) #foreign kernel32;` becomes `... #foreign kernel32; @WritesOutput(0)`
"""

import re

NOTES = {
    'Windows': {
        'GetStdHandle': '@ReturnsStandardHandle',
        'GlobalFree': '@MaybeFreesArgument',
        'LocalFree': '@MaybeFreesArgument',
        'RegCloseKey': '@FreesArgument',
        'WriteFile': '@WritesOutput(0)',
        'WriteConsoleA': '@WritesOutput(0)',
        'WriteConsoleW': '@WritesOutput(0)',
    },
}


def add(text, notes):
    """`text` with each note of `notes` ({function: note}) written after the foreign declaration of its function.

    >>> add('WriteFile :: (file: HANDLE) -> BOOL #c_call #foreign kernel32;\\n', {'WriteFile': '@WritesOutput(0)'})
    'WriteFile :: (file: HANDLE) -> BOOL #c_call #foreign kernel32; @WritesOutput(0)\\n'
    """
    for function, note in notes.items():
        declaration = re.compile(rf'^({re.escape(function)} :: \(.*#foreign [^;\n]*;)$', re.M)
        text, count = declaration.subn(rf'\1 {note}', text)
        if count != 1:
            raise ValueError(f'{function} has {count} foreign declarations, not one, to write {note} after')
    return text
