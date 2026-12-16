"""The imports between the parts the POSIX declarations are written in (`internal/bindings/posix/<part>`).

A part imports the parts that declare the names it uses. They are read from the parts' text, so a name in a size, a
default or a constant counts as well as one in a type.
"""

import re

PREFIX = "internal/bindings/posix"

# A constant, a type or a procedure (`NAME ::`), or a variable (`name: type`, which is only a declaration at file scope).
DEFINITION = re.compile(r"^\s*([A-Za-z_]\w*)\s*::")
VARIABLE = re.compile(r"^\s*([A-Za-z_]\w*)\s*:(?!:)")
# A name used as a type, value or callee: not a member or parameter being declared (`name:`), not behind a `.` or a `,`
# (`cast,trunc`).
WORD = re.compile(r"(?<![\w.,])([A-Za-z_]\w*)(?!\w)(?!\s*:(?!:))")


def without_comments_and_strings(text):
    """`text` without its comments, with each string empty."""
    text = re.sub(r"//[^\n]*", "", text)
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.DOTALL)
    return re.sub(r'"(?:\\.|[^"\\])*"', '""', text)


def scan(text):
    """The names declared anywhere, the ones declared at file scope (also inside the `#if` blocks, not inside a record
    or an enum), the ones of those that another file can see (after `#scope_export` rather than `#scope_file`) and the
    names used.
    """
    anywhere, top, exported, used, nesting, private = set(), set(), set(), set(), [], False

    for line in without_comments_and_strings(text).splitlines():
        stripped = line.strip()

        if stripped in ("#scope_file", "#scope_export"):
            private = stripped == "#scope_file"
            continue

        closed = nesting.pop() if stripped.startswith("}") and nesting else None

        at_file_scope = all(kind == "if" for kind in nesting)
        match = DEFINITION.match(line) or (VARIABLE.match(line) if at_file_scope else None)

        if match:
            anywhere.add(match.group(1))

        if match and at_file_scope:
            top.add(match.group(1))
            if not private:
                exported.add(match.group(1))

        # What follows `::` is the value; what comes before it is the name being declared.
        used.update(WORD.findall(line[match.end() :] if match else line))

        if stripped.endswith("{"):
            # `} else {` continues the `#if` it follows.
            is_if = re.match(r"(\}\s*)?(else\s+)?#if\b", stripped) or (closed == "if" and re.match(r"\}\s*else\s*\{$", stripped))
            nesting.append("if" if is_if else "other")

    return anywhere, exported, used


def definitions(text):
    """The names `text` declares for other files: at file scope, outside `#scope_file`."""
    return scan(text)[1]


def dependencies(parts, handwritten=None):
    """For each part of `parts` ({name: text}), the sorted names of the other parts that declare a name it uses.
    `handwritten` ({name: text}) is what a part declares beside its generated text, which the other parts may use.

    A name two parts declare is an error, and so are parts that import each other (through any number of parts).
    """
    handwritten = handwritten or {}
    owner = {}
    for part, text in parts.items():
        for name in definitions(text) | definitions(handwritten.get(part, "")):
            if name in owner:
                raise ValueError(f"{name} is declared in {owner[name]} and in {part}")
            owner[name] = part

    found = {}
    for part, text in parts.items():
        declared, _, used = (a | b for a, b in zip(scan(text), scan(handwritten.get(part, ""))))
        found[part] = sorted({owner[name] for name in used - declared if name in owner} - {part})

    find_cycle(found)
    return found


def find_cycle(imports):
    """Raises a `ValueError` naming the parts of a cycle in `imports` ({part: [parts it imports]}), if there is one."""
    done, path = set(), []

    def visit(part):
        if part in path:
            cycle = path[path.index(part) :] + [part]
            raise ValueError("parts import each other: " + " -> ".join(cycle))
        if part in done:
            return
        path.append(part)
        for other in imports[part]:
            visit(other)
        path.pop()
        done.add(part)

    for part in imports:
        visit(part)


def alias(part):
    """The name a part is imported under: `dynamic-loading` is `Posix_Dynamic_Loading`.

    >>> alias("dynamic-loading")
    'Posix_Dynamic_Loading'
    """
    return "Posix_" + "_".join(word.capitalize() for word in part.split("-"))


def add_imports(text, names):
    """`text` with each part in `names` imported at the start of its `#scope_export` section, and `using` them, so the
    declarations of a part are reached through the parts that name them (`Posix_Time.tm` is the record whether the
    headers declare it in `time` or in `types`)."""
    if not names:
        return text

    lines = "".join(f'using {alias(name)} :: #import "{PREFIX}/{name}";\n' for name in names)
    head, marker, rest = text.partition("#scope_export\n")
    return head + marker + "\n" + lines + rest


def is_empty(text):
    """Whether the part declares nothing for other files: what the generator ends a part with (a `#scope_file` that
    imports what its helpers use) is not a declaration."""
    return not definitions(text)


def separate_enum_names(parts):
    """`parts` ({name: text}) with each enum that more than one part declares renamed, in every part but the first,
    to its name and the part's (`IN` of the second part is `IN_poll`). The generator names an enum that has no name of
    its own after its values or `anon_enum` and numbers a name two enums share, but it does that for the declarations
    it writes: each part would repeat the names of the others, which clash in the module that imports them all.

    A name that any part declares other than as an enum is an error.
    """
    owners = {}
    for part, text in parts.items():
        for name in definitions(text):
            owners.setdefault(name, []).append(part)

    result = dict(parts)
    for name, declaring in owners.items():
        if len(declaring) == 1:
            continue
        for part in declaring:
            if not re.search(rf"^{re.escape(name)} :: enum(_flags)? ", parts[part], re.M):
                raise ValueError(f"{name} is declared in {' and in '.join(declaring)}, not only as enums")
        for part in declaring[1:]:
            renamed = f"{name}_{re.sub(r'\W', '_', part)}"
            result[part] = re.sub(rf"(?<![\w.]){re.escape(name)}(?!\w)", renamed, result[part])
    return result


def drop_unused_private(text):
    """`text` without the definitions of its `#scope_file` section that nothing else names. Every part is written
    with the module's whole preamble (the libraries, the compiler's variadic list), and most use little of it."""
    head, marker, rest = text.partition("#scope_export\n")
    before, scope, private = head.partition("#scope_file\n")
    if not scope or not marker:
        return text

    chunks, current, depth = [], [], 0
    for line in private.split("\n"):
        current.append(line)
        depth += line.count("{") - line.count("}")
        if depth == 0 and line.strip() and not line.strip().startswith("//"):
            chunks.append(current)
            current = []

    def words(lines):
        return set(WORD.findall(without_comments_and_strings("\n".join(lines))))

    def defines(chunk):
        return definitions("\n".join(chunk))

    kept = list(chunks)
    # Dropping a chunk can leave the names another one uses unnamed, so go until nothing more goes (at most once
    # for each chunk).
    for _ in chunks:
        unused = [
            chunk
            for chunk in kept
            if defines(chunk)
            and not defines(chunk)
            & words([rest] + [line for other in kept if other is not chunk for line in other])
        ]
        if not unused:
            break
        kept = [chunk for chunk in kept if chunk not in unused]

    return before + scope + "".join(line + "\n" for chunk in kept for line in chunk) + "\n".join(current) + marker + rest


def drop_unused_import(text, module, names):
    """`text` without its `#import "<module>";` when it names none of `names`, the names `module` declares, that it
    does not declare itself (a member can be called `min`)."""
    line = f'#import "{module}";\n'
    if line not in text:
        return text

    rest = text.replace(line, "", 1)
    declared, _, used = scan(rest)
    if names & (used - declared):
        return text

    return rest
