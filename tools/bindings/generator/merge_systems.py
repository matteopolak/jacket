"""One declarations file from the same module read for several systems.

A header reads differently on each system (the width of `long`, the handle types of the windowing system), but most
of what it declares does not. `merge` writes what every system declares the same way once, and a declaration that
differs inside `#if OS == .X { ... }`, so the module is one file that holds each difference where it happens:

    merge({'macos': macos_text, 'linux': linux_text, 'windows': windows_text})

Docs: docs/maintainers/tools/native-bindings.md.
"""

import re

# What selects a system.
JAI_CONDITIONS = {'macos': 'OS == .MACOS', 'linux': 'OS == .LINUX', 'windows': 'OS == .WINDOWS'}


def pieces(text):
    """The top-level declarations of `text`, each with the comment before it and the blank lines after it.

    A piece starts at a line with no indentation once the one before has its declaration, so a record's own lines
    stay inside it. A layout `#assert` and a scope directive are a piece each.

    >>> pieces('A :: 1;\\n// B\\nB :: struct {\\n\\n    x: s32;\\n}\\n\\n#assert(size_of(B) == 4);\\n')
    ['A :: 1;\\n', '// B\\nB :: struct {\\n\\n    x: s32;\\n}\\n\\n', '#assert(size_of(B) == 4);\\n']

    A recipe's text has the comments of a record's members at the start of their lines.

    >>> pieces('C :: struct {\\n x: s32;\\n// About y. {\\n y: s32;\\n}\\nD :: "{";\\n')
    ['C :: struct {\\n x: s32;\\n// About y. {\\n y: s32;\\n}\\n', 'D :: "{";\\n']
    """
    result = []
    current = []
    declared = False
    depth = 0
    for line in text.splitlines():
        top = not depth and bool(line) and line[0] not in ' \t}'
        code = TEXT_OR_COMMENT.sub(lambda found: '""' if found.group(1) else '', line)
        depth += code.count('{') - code.count('}')
        if top and current and (declared or line.startswith(('#assert', '#scope_'))):
            result.append(current)
            current = []
            declared = False
        current.append(line)
        if top and not line.startswith('//'):
            declared = True
    if current:
        result.append(current)
    return ['\n'.join(piece) + '\n' for piece in result if ''.join(piece).strip()]


def indented(text):
    return '\n'.join('    ' + line if line else line for line in text.split('\n'))


def variants(segments, order, conditions):
    """`segments`, each system's pieces between two anchors, as the text that stands for them.

    The pieces every system has are written as they are. Otherwise the systems that agree share one `#if` branch and
    the largest such group is the `else`, so a system a later `#if` leaves out takes it.
    """
    texts = {system: ''.join(segments[system]).strip('\n') for system in order}
    groups = {}
    for system in order:
        groups.setdefault(texts[system], []).append(system)
    if len(groups) == 1:
        return ''.join(segments[order[0]])
    # The group the others are written against is the one with the most systems, the latest on a tie.
    fallback = max(groups.values(), key=lambda systems: (len(systems), order.index(systems[-1])))
    branches = []
    for text, systems in groups.items():
        if systems is not fallback:
            branches.append((' || '.join(conditions[system] for system in systems), text))
    last = texts[fallback[0]]
    if len(branches) == 1 and not branches[0][1]:
        return f'#if !({branches[0][0]}) {{\n{indented(last)}\n}}\n\n'
    text = ' else '.join(f'#if {condition} {{\n{indented(text)}\n}}' if text else f'#if {condition} {{\n}}'
                         for condition, text in branches)
    if last:
        text += f' else {{\n{indented(last)}\n}}'
    return text + '\n\n'


def identity(piece):
    """What names a piece across the readings: the name it declares, or for a layout `#assert` the layout it checks
    without the value it expects, or else its first line of code, so a value that differs by system is still one
    declaration.

    >>> identity('// Doc.\\nA :: 1;\\n')
    'A'
    >>> identity('#assert(size_of(A) == 4);\\n')
    '#assert(size_of(A)'
    >>> identity('int a(void);\\n')
    'int a(void);'
    """
    for line in piece.splitlines():
        if not line or line.startswith('//'):
            continue
        named = re.match(r'[A-Za-z_]\w*(?= ::)', line)
        if named:
            return named.group()
        if line.startswith('#assert'):
            return re.split(r'\s(?:==|!=|<=|>=|<|>)\s', line, maxsplit=1)[0]
        return line
    return ''


# A text, which can hold a `//`, or a comment up to the end of its line.
TEXT_OR_COMMENT = re.compile(r'("(?:\\.|[^"\\])*")|//.*')


def code_of(piece):
    """The lines of `piece` that hold code, without their `//` comments.

    >>> code_of('// Doc.\\nA :: "http://a"; // after\\n')
    ['A :: "http://a";']
    """
    lines = (TEXT_OR_COMMENT.sub(lambda found: found.group(1) or '', line).rstrip() for line in piece.splitlines())
    return [line for line in lines if line]


def with_shared_comments(found):
    """`found`, the piece each system has of one declaration, where a piece without a comment is replaced by the one
    the other systems have of the same code with theirs, when they agree on it.

    The comments of an Apple SDK's headers are left out of its reading, so they come from the others' headers.
    """
    documented = {}
    for piece in found.values():
        if piece is not None and '//' in piece and code_of(piece) != [line for line in piece.splitlines() if line]:
            documented.setdefault(tuple(code_of(piece)), set()).add(piece)

    def shared(piece):
        texts = documented.get(tuple(line for line in piece.splitlines() if line), ())
        return next(iter(texts)) if len(texts) == 1 else piece

    return {system: piece and shared(piece) for system, piece in found.items()}


def slots(pieces_by_system, order):
    """The declarations of all the systems as one list in a stable order: [((scope, identity, nth), pieces)], with the
    piece each system has (None for one that lacks it).

    The first system's order stands. A declaration only a later system has follows the one before it there, and one
    that system declares elsewhere stays where it was first placed. A declaration is the same one on two systems only
    within a scope (`#scope_file`, `#scope_export`), so a scope's declarations never move into another.
    """
    keyed = {}
    sequences = {}
    for system in order:
        scope, seen, sequence, scopes = '', {}, [], 0
        for piece in pieces_by_system[system]:
            name = identity(piece)
            if name.startswith('#scope_'):
                scopes += 1
                scope = f'{name}#{scopes}'
            nth = seen[(scope, name)] = seen.get((scope, name), -1) + 1
            key = (scope, name, nth)
            keyed[(system, key)] = piece
            sequence.append(key)
        sequences[system] = sequence
    follows = {}
    known = set(sequences[order[0]])
    for system in order[1:]:
        previous = None
        for key in sequences[system]:
            if key not in known:
                known.add(key)
                follows.setdefault(previous, []).append(key)
            previous = key
    result = []

    def place(key):
        result.append(key)
        for later in follows.get(key, []):
            place(later)

    for later in follows.get(None, []):
        place(later)
    for key in sequences[order[0]]:
        place(key)
    return [(key, with_shared_comments({system: keyed.get((system, key)) for system in order})) for key in result]


def merge(texts, order=None, conditions=JAI_CONDITIONS):
    """The declarations `texts` (system to text) share, once, with each difference in an `#if OS == .X` block.

    A declaration is the same on two systems only when its whole text is the same, or when one has no comments and is
    otherwise the same (`with_shared_comments`). What every system declares alike
    is written once, where the first system has it. The declarations that differ, or that only some systems have, are
    written in one block for each way the systems split between their texts, in the place of the first of them and in
    the order they have there: a declaration never leaves its scope.

    >>> merge({'x64': 'A :: 1;\\nB :: 2;\\n', 'x86': 'A :: 1;\\nB :: 3;\\n'}, ['x64', 'x86'], {'x64': 'CPU == .X64', 'x86': 'CPU == .X86'})
    'A :: 1;\\n#if CPU == .X64 {\\n    B :: 2;\\n} else {\\n    B :: 3;\\n}\\n'
    """
    order = order or sorted(texts)
    declarations = slots({system: pieces(texts[system]) for system in order}, order)
    items = []
    chains = {}
    for (scope, name, _), found in declarations:
        distinct = {}
        for system in order:
            distinct.setdefault(found[system], []).append(system)
        if len(distinct) == 1 and None not in distinct:
            items.append(next(iter(distinct)))
            continue
        # A module's imports are the same for every system: one that any system needs is written once, outside a block.
        if name.startswith('#import ') and len(distinct) == 2 and None in distinct:
            items.append(next(piece for piece in distinct if piece is not None))
            continue
        # The ways the systems split between texts: the systems that have the same text are one group.
        shape = frozenset(frozenset(systems) for systems in distinct.values())
        if not name.startswith('#scope_'):
            if (scope, shape) not in chains:
                chains[(scope, shape)] = [found]
                items.append(chains[(scope, shape)])
            else:
                chains[(scope, shape)].append(found)
        elif items and isinstance(items[-1], list) and isinstance(items[-1][0], tuple) and items[-1][0][0] == shape:
            items[-1].append((shape, found))
        else:
            items.append([(shape, found)])
    out = []
    for item in items:
        if isinstance(item, str):
            out.append(item)
            continue
        found = [piece[1] if isinstance(piece, tuple) else piece for piece in item]
        out.append(variants({system: [piece[system] for piece in found if piece[system] is not None] for system in order},
                            order, conditions))
    return ''.join(out).rstrip('\n') + '\n'


def fold(produced, classify, order, conditions=JAI_CONDITIONS):
    """The files `produced` (name to text) with the ones that read the same module for several systems or CPUs
    written once: `classify(name)` gives `(file, key)` for a file that is one reading of `file`, or None for a file
    that stands alone. Returns the merged files (name to text) and the names of the files they replace.

    >>> merged, replaced = fold({'a-x64.jai': 'A :: 1;\\n', 'a-arm64.jai': 'A :: 1;\\n', 'b.jai': 'B :: 1;\\n'},
    ...                         lambda name: (name[:-len('.jai')].rsplit('-', 1)[0] + '.jai', name[:-len('.jai')].rsplit('-', 1)[1])
    ...                         if '-' in name else None, ['x64', 'arm64'], {'x64': 'CPU == .X64', 'arm64': 'CPU == .ARM64'})
    >>> merged, replaced
    ({'a.jai': 'A :: 1;\\n'}, ['a-x64.jai', 'a-arm64.jai'])
    """
    readings = {}
    replaced = []
    for name, text in produced.items():
        found = classify(name)
        if found is not None:
            file, key = found
            readings.setdefault(file, {})[key] = text
            replaced.append(name)
    merged = {}
    for file, texts in readings.items():
        keys = [key for key in order if key in texts]
        merged[file] = merge(texts, order=keys, conditions=conditions)
    return merged, replaced
