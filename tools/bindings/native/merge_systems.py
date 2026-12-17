"""One declarations file from the same module read for several systems.

A header reads differently on each system (the width of `long`, the handle types of the windowing system), but most
of what it declares does not. `merge` writes what every system declares the same way once, and a declaration that
differs inside `#if OS == .X { ... }`, so the module is one file that holds each difference where it happens:

    merge({'macos': macos_text, 'linux': linux_text, 'windows': windows_text})

Docs: docs/maintainers/tools/native-bindings.md.
"""

import difflib

# What selects a system, in Jai and in C.
JAI_CONDITIONS = {'macos': 'OS == .MACOS', 'linux': 'OS == .LINUX', 'windows': 'OS == .WINDOWS'}
C_CONDITIONS = {'macos': 'defined(__APPLE__)', 'linux': 'defined(__linux__)', 'windows': 'defined(_WIN32)'}


def pieces(text):
    """The top-level declarations of `text`, each with the comment before it and the blank lines after it.

    A piece starts at a line with no indentation once the one before has its declaration, so a record's own lines
    stay inside it. A layout `#assert` and a scope directive are a piece each.

    >>> pieces('A :: 1;\\n// B\\nB :: struct {\\n\\n    x: s32;\\n}\\n\\n#assert(size_of(B) == 4);\\n')
    ['A :: 1;\\n', '// B\\nB :: struct {\\n\\n    x: s32;\\n}\\n\\n', '#assert(size_of(B) == 4);\\n']
    """
    result = []
    current = []
    declared = False
    for line in text.splitlines():
        top = bool(line) and line[0] not in ' \t}'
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
    if conditions is C_CONDITIONS:
        if len(branches) == 1 and not branches[0][1]:
            return f'#if !({branches[0][0]})\n{last}\n#endif\n\n'
        text = ''.join(f'#{"elif" if index else "if"} {condition}\n' + (text + '\n' if text else '')
                       for index, (condition, text) in enumerate(branches))
        if last:
            text += f'#else\n{last}\n'
        return text + '#endif\n\n'
    if len(branches) == 1 and not branches[0][1]:
        return f'#if !({branches[0][0]}) {{\n{indented(last)}\n}}\n\n'
    text = ' else '.join(f'#if {condition} {{\n{indented(text)}\n}}' if text else f'#if {condition} {{\n}}'
                         for condition, text in branches)
    if last:
        text += f' else {{\n{indented(last)}\n}}'
    return text + '\n\n'


def merge(texts, order=None, conditions=JAI_CONDITIONS):
    """The declarations `texts` (system to text) share, once, with each difference in an `#if OS == .X` block.

    Every system's text must hold the pieces the shared ones are matched on; a piece only one system declares
    is written for that system alone.
    """
    order = order or sorted(texts)
    split = {system: pieces(texts[system]) for system in order}
    base = order[0]
    # base index -> index in the other system, for each piece both read alike.
    matches = {}
    for system in order[1:]:
        found = {}
        matcher = difflib.SequenceMatcher(None, split[base], split[system], autojunk=False)
        for block in matcher.get_matching_blocks():
            for offset in range(block.size):
                found[block.a + offset] = block.b + offset
        matches[system] = found
    anchors = [index for index in range(len(split[base])) if all(index in matches[system] for system in order[1:])]
    anchors.append(len(split[base]))
    starts = {system: 0 for system in order}
    out = []
    for anchor in anchors:
        stops = {base: anchor, **{system: matches[system][anchor] if anchor < len(split[base]) else len(split[system])
                                   for system in order[1:]}}
        segments = {system: split[system][starts[system]:stops[system]] for system in order}
        if any(segments.values()):
            out.append(variants(segments, order, conditions))
        if anchor < len(split[base]):
            out.append(split[base][anchor])
        starts = {system: stops[system] + 1 for system in order}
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
