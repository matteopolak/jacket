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

NAME_LINK = re.compile(r'\[([A-Za-z_]\w*)\]')

NOTES = {
    'Debug_Native': {'developer_debug_free_symbols': '@FreesArgument'},
    'POSIX_macos': {'freeaddrinfo': '@FreesArgument'},
    'POSIX_linux': {'freeaddrinfo': '@FreesArgument'},
    'POSIX_android': {'freeaddrinfo': '@FreesArgument'},
    'Windows': {
        'ExitProcess': '@Exits',
        'GetStdHandle': '@ReturnsStandardHandle',
        'GlobalFree': '@MaybeFreesArgument',
        'LocalFree': '@MaybeFreesArgument',
        'RegCloseKey': '@FreesArgument',
        'WriteFile': '@WritesOutput(0)',
        'WriteConsoleA': '@WritesOutput(0)',
        'WriteConsoleW': '@WritesOutput(0)',
    },
    'Winsock': {'closesocket': '@FreesArgument', 'freeaddrinfo': '@FreesArgument'},
    'C_Runtime_Windows': {'_write': '@WritesOutput(0)'},
    **{module: {'free': '@FreesArgument', 'abort': '@Exits', 'exit': '@Exits', 'close': '@FreesArgument', 'write': '@WritesOutput(0)'}
       for module in ('Libc_linux', 'Libc_android', 'Libc_macos', 'Libc_ios', 'Libc_wasm')},
    'Libc_windows': {'free': '@FreesArgument', 'abort': '@Exits', 'exit': '@Exits'},
    **{f'GL_Stdio_{system}': {'printf': '@WritesOutput'} for system in ('linux', 'macos', 'windows')},
    'WASI_Libc': {'close': '@FreesArgument', 'fclose': '@FreesArgument', 'exit': '@Exits'},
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


def add_to_parts(parts, notes):
    """`parts` ({name: text}) with each note of `notes` written after the foreign declaration of its function, which
    exactly one of the parts declares.

    >>> add_to_parts({'a': 'f :: () #foreign k;\\n', 'b': ''}, {'f': '@N'})
    {'a': 'f :: () #foreign k; @N\\n', 'b': ''}
    """
    parts = dict(parts)
    for function, note in notes.items():
        declaration = re.compile(rf'^({re.escape(function)} :: \(.*#foreign [^;\n]*;)$', re.M)
        found = [name for name, text in parts.items() if declaration.search(text)]
        count = sum(len(declaration.findall(parts[name])) for name in found)
        if count != 1:
            raise ValueError(f'{function} has {count} foreign declarations, not one, to write {note} after')
        parts[found[0]] = declaration.sub(rf'\1 {note}', parts[found[0]])
    return parts


def plain_brackets(text):
    """`text` with each `[NAME]` in a comment written as `` `NAME` ``.

    A header's prose puts names in brackets (`[SHUT_RD] = No more receptions`), which the doc comments of Jai read as links;
    a link to a name the page does not have is an error in the documentation build. Code outside comments is left alone.

        plain_brackets('// HOW is [SHUT_RD].')    # '// HOW is `SHUT_RD`.'
    """
    lines = []
    for line in text.split('\n'):
        start = line.find('//')
        if start >= 0:
            line = line[:start] + NAME_LINK.sub(r'`\1`', line[start:])
        lines.append(line)
    return '\n'.join(lines)
