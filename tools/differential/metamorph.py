"""Source transformations that must not change what a Jai program means, and the comparison of results.

This is the library behind `tools/differential/jaic_meta.py` (tools/differential/jaic_meta.py). It reads and
writes text only; running the compiler is `jaic_meta.py`'s job.

A `Program` is a directory, the entry file to compile and a set of edited or added files over that
directory. A transformation takes a program and a random generator and returns a new program, or None
when it does not apply. Besides the new text, a program remembers where every line came from, so a
diagnostic in the transformed program can be mapped back to the line it came from in the original, and
which locals were renamed, so names in messages can be mapped back too.

Every transformation below is one the language promises to leave the result unchanged
(tools/differential/jaic_meta.py says why, one by one). A transformation that is not clearly promised does not
belong here.
"""
from __future__ import annotations

import bisect
import itertools
import functools
import hashlib
import os
import random
import re
from dataclasses import dataclass, field, replace
from pathlib import Path

from toolkit.repo import ROOT

# A small lexer: just enough of the language to find statement boundaries, strings and comments.

IDENT = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")
NUMBER = re.compile(r"0[xX][0-9a-fA-F_]+|0[bB][01_]+|\d[\d_]*(?:\.(?!\.)[\d_]*)?(?:[eE][+-]?\d+)?")
PUNCT = re.compile(r"<<=|>>=|>>>|<<|>>|::|:=|==|!=|<=|>=|&&|\|\||->|\.\.|\+=|-=|\*=|/=|%=|&=|\|=|\^=|[^\sA-Za-z0-9_]")
SPACE = re.compile(r"\s+")


@dataclass(frozen=True)
class Tok:
    kind: str  # ws comment string here ident num punct dir note
    start: int
    end: int


def lex(text: str) -> list[Tok]:
    """Every token of `text`, white space and comments included, so the tokens cover the text.

    >>> [t.kind for t in lex('a :: 1; // c')]
    ['ident', 'ws', 'punct', 'ws', 'num', 'punct', 'ws', 'comment']
    """
    toks: list[Tok] = []
    i, n = 0, len(text)
    while i < n:
        c = text[i]
        if c.isspace():
            j = SPACE.match(text, i).end()
            toks.append(Tok("ws", i, j))
        elif text.startswith("//", i):
            j = text.find("\n", i)
            j = n if j < 0 else j
            toks.append(Tok("comment", i, j))
        elif text.startswith("/*", i):
            depth, j = 1, i + 2
            while j < n and depth:
                if text.startswith("/*", j):
                    depth, j = depth + 1, j + 2
                elif text.startswith("*/", j):
                    depth, j = depth - 1, j + 2
                else:
                    j += 1
            toks.append(Tok("comment", i, j))
        elif c == '"':
            j = i + 1
            while j < n and text[j] != '"' and text[j] != "\n":
                j += 2 if text[j] == "\\" else 1
            j = min(j + 1, n) if j < n and text[j] == '"' else min(j, n)
            toks.append(Tok("string", i, j))
        elif c == "#":
            m = IDENT.match(text, i + 1)
            if not m:
                toks.append(Tok("punct", i, i + 1))
                i += 1
                continue
            j = m.end()
            if m.group() == "string":
                j = _here_string_end(text, j)
                toks.append(Tok("here", i, j))
            else:
                toks.append(Tok("dir", i, j))
        elif c == "@" and IDENT.match(text, i + 1):
            j = IDENT.match(text, i + 1).end()
            toks.append(Tok("note", i, j))
        elif c.isalpha() or c == "_":
            j = IDENT.match(text, i).end()
            toks.append(Tok("ident", i, j))
        elif c.isdigit():
            j = NUMBER.match(text, i).end()
            toks.append(Tok("num", i, j))
        else:
            j = PUNCT.match(text, i).end()
            toks.append(Tok("punct", i, j))
        i = toks[-1].end
    return toks


def _here_string_end(text: str, j: int) -> int:
    """The end of a `#string TAG` here-string whose directive name ends at `j`."""
    n = len(text)
    while text.startswith(",", j):  # flags: `#string,cr TAG`
        m = IDENT.match(text, j + 1)
        j = m.end() if m else j + 1
    # The tag may follow blank lines and comments.
    while j < n:
        if text[j].isspace():
            j += 1
        elif text.startswith("//", j):
            j = text.find("\n", j)
            j = n if j < 0 else j
        elif text.startswith("/*", j):
            k = text.find("*/", j + 2)
            j = n if k < 0 else k + 2
        else:
            break
    m = IDENT.match(text, j)
    if not m:
        return j
    tag = m.group()
    after = text.find("\n", m.end())
    if after < 0:
        return n
    end = re.compile(r"^[ \t]*" + re.escape(tag) + r"(?![A-Za-z0-9_])", re.MULTILINE).search(text, after + 1)
    return end.end() if end else n


def significant(toks: list[Tok]) -> list[Tok]:
    return [t for t in toks if t.kind not in ("ws", "comment")]


# The top-level layout of a file: declarations, directives and the lines they occupy.

SCOPE_DIRECTIVES = {"#scope_file", "#scope_module", "#scope_export"}


@dataclass
class Item:
    start: int
    end: int
    kind: str  # decl import scope pinned
    names: list[str]
    first: int = 0  # index of the first significant token


def split_items(text: str, sig: list[Tok]) -> list[Item]:
    """The top-level statements of a file.

    A statement ends at a `;` outside brackets, at the `}` that closes its last block, or at the end of a
    here-string. A `}` followed by `else` or by another block continues the statement, one followed by `;`
    takes it in.

    >>> t = 'a :: 1;\\nf :: () {\\n  x := {};\\n}\\nb := 2;'
    >>> [(i.kind, i.names) for i in split_items(t, significant(lex(t)))]
    [('decl', ['a']), ('decl', ['f']), ('decl', ['b'])]
    """
    items: list[Item] = []
    n, i = len(sig), 0

    def punct(t: Tok, s: str) -> bool:
        return t.kind == "punct" and text[t.start:t.end] == s

    while i < n:
        first = sig[i]
        word = text[first.start:first.end]
        if first.kind == "dir" and word in SCOPE_DIRECTIVES:
            items.append(Item(first.start, first.end, "scope", [], i))
            i += 1
            continue
        j, depth = i, 0
        while j < n:
            t = sig[j]
            if t.kind == "here" and depth == 0:
                j += 1
                if j < n and punct(sig[j], ";"):
                    j += 1
                break
            if t.kind == "punct":
                s = text[t.start:t.end]
                if s in "([{":
                    depth += 1
                elif s in ")]}":
                    depth = max(0, depth - 1)
                    if depth == 0 and s == "}":
                        j += 1
                        if j < n and punct(sig[j], ";"):
                            j += 1
                        elif j < n and sig[j].kind == "ident" and text[sig[j].start:sig[j].end] == "else":
                            continue
                        elif j < n and punct(sig[j], "{"):
                            continue  # `S :: struct (T: Type) #modify { ... } { ... }`: the body follows
                        elif j < n and sig[j].kind == "dir" and text[sig[j].start:sig[j].end] == "#modify":
                            continue  # a procedure may have several `#modify` blocks
                        break
                elif s == ";" and depth == 0:
                    j += 1
                    break
            j += 1
        j = max(j, i + 1)
        last = sig[j - 1]
        kind, names = classify(text, sig[i:j])
        items.append(Item(first.start, last.end, kind, names, i))
        i = j
    return items


def classify(text: str, toks: list[Tok]) -> tuple[str, list[str]]:
    first = toks[0]
    if first.kind == "dir":
        return ("import" if text[first.start:first.end] in ("#import", "#load") else "pinned"), []
    if first.kind != "ident":
        return "pinned", []
    names, k = [], 0
    while k < len(toks) and toks[k].kind == "ident":
        word = text[toks[k].start:toks[k].end]
        names.append(word)
        k += 1
        if k < len(toks) and text[toks[k].start:toks[k].end] == ",":
            k += 1
            continue
        break
    if k < len(toks) and text[toks[k].start:toks[k].end] in ("::", ":=", ":") and "using" not in names:
        return "decl", names
    return "pinned", []


@dataclass
class Chunk:
    lo: int  # first line (0-based), including a doc comment directly above
    hi: int  # last line, inclusive
    movable: bool
    segment: int
    kinds: set[str]
    names: list[str]


@dataclass
class Layout:
    lines: list[str]
    chunks: list[Chunk]
    inside: set[int]  # lines that begin inside a token spanning lines (a here-string, a block comment)
    scoped: bool  # the file has a scope directive


def line_starts(text: str) -> list[int]:
    starts, pos = [0], 0
    for line in text.splitlines(keepends=True):
        pos += len(line)
        starts.append(pos)
    return starts


# What makes the compiler take a file's leading comments to say a tool wrote it, so its lints are off
# (`Site::generated`).
GENERATED = re.compile(r"automatically generated|auto-generated|generated (?:by|from|with|only from)|regenerate with|"
                       r"do not (?:hand-)?edit", re.I)


def header_length(lines: list[str]) -> int:
    """The leading lines that only mean what they do at the top of a file: a `#!` line, and the comments
    saying the file was generated."""
    shebang = 1 if lines and lines[0].startswith("#!") else 0
    end = shebang
    while end < min(len(lines), 10) and lines[end].lstrip().startswith("//") and "jailint:" not in lines[end]:
        end += 1
    return end if any(GENERATED.search(line) for line in lines[shebang:end]) else shebang


def analyze(text: str) -> Layout:
    """The lines of `text` and the line ranges its top-level statements occupy.

    Statements that share a line are one chunk; comment lines directly above a statement belong to it.
    A chunk is movable when every statement in it is a declaration or an import or load directive.
    """
    lines = text.splitlines(keepends=True)
    starts = line_starts(text)
    toks = lex(text)
    sig = significant(toks)
    inside: set[int] = set()
    for t in toks:
        if t.kind in ("here", "comment", "string"):
            a, b = bisect.bisect_right(starts, t.start) - 1, bisect.bisect_right(starts, max(t.start, t.end - 1)) - 1
            inside.update(range(a + 1, b + 1))
    chunks: list[Chunk] = []
    segment, scoped = 0, False
    for item in split_items(text, sig):
        lo = bisect.bisect_right(starts, item.start) - 1
        hi = bisect.bisect_right(starts, max(item.start, item.end - 1)) - 1
        floor = chunks[-1].hi + 1 if chunks else header_length(lines)
        while lo - 1 >= floor and lines[lo - 1].lstrip().startswith("//"):
            lo -= 1
        if item.kind == "scope":
            scoped = True
            segment += 1
        movable = item.kind in ("decl", "import")
        # An `else` on its own line is still of the `#if` above it: nothing goes between them.
        orphan_else = text[item.start:item.start + 4] == "else" and not text[item.start + 4:item.start + 5].isidentifier()
        if chunks and (lo <= chunks[-1].hi or orphan_else) and chunks[-1].segment == segment:
            prev = chunks[-1]
            prev.hi = max(prev.hi, hi)
            prev.movable &= movable
            prev.kinds.add(item.kind)
            prev.names += item.names
        else:
            chunks.append(Chunk(lo, hi, movable, segment, {item.kind}, list(item.names)))
        if item.kind == "scope":
            segment += 1
    return Layout(lines, chunks, inside, scoped)


# Programs

Origin = tuple  # (file, line) of the original, or None for a line a transformation added


@dataclass(frozen=True)
class Harness:
    """Compile the program through a build program that adds `text` as a string at `message`.

    `message` None adds nothing: the control a transformed program is compared with."""

    message: str | None = None  # FILE TYPECHECKED PHASE
    text: str = ""
    origin: tuple = ()  # per line of `text`: the (file, line) it came from


@dataclass(frozen=True)
class Program:
    root: Path
    entry: str  # posix path below root
    files: dict = field(default_factory=dict)  # path -> text, edited or added
    origin: dict = field(default_factory=dict)  # path -> tuple of Origin per line, for edited files
    names: dict = field(default_factory=dict)  # new local name -> old name
    harness: Harness | None = None
    applied: tuple = ()
    order_changed: bool = False  # declarations moved: which error comes first may change
    moves_lines: bool = False

    def read(self, rel: str) -> str:
        if rel in self.files:
            return self.files[rel]
        return (self.root / rel).read_text(errors="surrogateescape", encoding="utf-8")

    def exists(self, rel: str) -> bool:
        return rel in self.files or (self.root / rel).is_file()

    def project_files(self) -> list[str]:
        """The entry and the files it `#load`s, transitively, that exist below the root."""
        seen: list[str] = []
        todo = [self.entry]
        while todo:
            rel = todo.pop(0)
            if rel in seen or not rel.endswith(".jai") or not self.exists(rel):
                continue
            seen.append(rel)
            for m in LOAD.finditer(self.read(rel)):
                parent = rel.rsplit("/", 1)[0] + "/" if "/" in rel else ""
                target = normalize_posix(parent + m.group(1))
                if target:
                    todo.append(target)
        return seen

    def line_origin(self, rel: str, line: int):
        """(file, line) in the original program for a 1-based line of `rel`; None if added."""
        origin = self.origin.get(rel)
        if origin is None:
            return (rel, line)
        return origin[line - 1] if 0 < line <= len(origin) else None

    def with_file(self, rel: str, text: str, origin: tuple, **changes) -> "Program":
        return replace(self, files={**self.files, rel: text}, origin={**self.origin, rel: origin}, **changes)


LOAD = re.compile(r'#load\s*\(?\s*"([^"]+)"')


def normalize_posix(path: str) -> str | None:
    parts: list[str] = []
    for part in path.split("/"):
        if part in ("", "."):
            continue
        if part == "..":
            if not parts:
                return None
            parts.pop()
        else:
            parts.append(part)
    return "/".join(parts)


def identity_origin(program: Program, rel: str, text: str) -> list:
    return [program.line_origin(rel, i + 1) for i in range(len(text.splitlines(keepends=True)))]


def join_lines(lines: list[str], origin: list) -> tuple[str, tuple]:
    """Text of `lines` with every line ending in a newline except the last, and the origins kept in step."""
    out = [text if text.endswith("\n") or k == len(lines) - 1 else text + "\n" for k, text in enumerate(lines)]
    return "".join(out), tuple(origin)


def source_origin(program: Program, rel: str, layout: Layout) -> list:
    return [program.line_origin(rel, i + 1) for i in range(len(layout.lines))]


# Transformations. Each returns a program or None; none of them touches a file it cannot read.

TRANSFORMS: dict = {}


def transform(name: str):
    def register(fn):
        TRANSFORMS[name] = fn
        fn.transform_name = name
        return fn
    return register


def pick_file(program: Program, rng: random.Random, usable) -> tuple[str, Layout] | None:
    """A project file, with its layout, that `usable(layout)` accepts; None when none does."""
    files = program.project_files()
    rng.shuffle(files)
    for rel in files:
        layout = analyze(program.read(rel))
        if usable(layout):
            return rel, layout
    return None


def movable_groups(layout: Layout) -> dict[int, list[int]]:
    groups: dict[int, list[int]] = {}
    for k, c in enumerate(layout.chunks):
        if c.movable:
            groups.setdefault(c.segment, []).append(k)
    return groups


@transform("shuffle")
def shuffle(program: Program, rng: random.Random) -> Program | None:
    """Permute the top-level declarations, imports and loads of a file.

    Declarations and directives that bind a name stay between the same scope directives, so every name
    keeps the scope it has. Comment lines directly above a declaration travel with it."""
    found = pick_file(program, rng, lambda layout: any(len(g) > 1 for g in movable_groups(layout).values()))
    if not found:
        return None
    rel, layout = found
    slot_of = {}
    for group in movable_groups(layout).values():
        order = group[:]
        for _ in range(8):
            rng.shuffle(order)
            if order != group:
                break
        slot_of.update(zip(group, order))
    # Overloads of a name keep their order: it settles a tie among them and which one a bare `$F` binds.
    by_name: dict[str, set[int]] = {}
    for k, c in enumerate(layout.chunks):
        for name in c.names:
            by_name.setdefault(name, set()).add(k)
    for members in by_name.values():
        if len(members) > 1:
            spots = sorted(k for k, src in slot_of.items() if src in members)
            sources = sorted(src for src in slot_of.values() if src in members)
            slot_of.update(zip(spots, sources))
    if all(a == b for a, b in slot_of.items()):
        return None
    origins = source_origin(program, rel, layout)
    lines, origin, cursor = [], [], 0
    for k, slot in enumerate(layout.chunks):
        lines += layout.lines[cursor:slot.lo]
        origin += origins[cursor:slot.lo]
        src = layout.chunks[slot_of.get(k, k)]
        lines += layout.lines[src.lo:src.hi + 1]
        origin += origins[src.lo:src.hi + 1]
        cursor = slot.hi + 1
    lines += layout.lines[cursor:]
    origin += origins[cursor:]
    text, origin = join_lines(lines, origin)
    return program.with_file(rel, text, origin, applied=program.applied + ("shuffle",), order_changed=True, moves_lines=True)


MODULE_BINDING = re.compile(r"#import|#load")


def relocatable(layout: Layout, k: int) -> bool:
    """Whether chunk `k` is a plain declaration that may leave its file: not an import or load, and not a
    named module (`M :: #import "M"`), which other directives such as `#poke_name` refer to by position."""
    c = layout.chunks[k]
    # An overload moved away from the others changes the order of the set.
    overloaded = any(name in other.names for j, other in enumerate(layout.chunks) if j != k for name in c.names)
    return c.movable and c.kinds == {"decl"} and not MODULE_BINDING.search("".join(layout.lines[c.lo:c.hi + 1])) \
        and not overloaded


FILE_SENSITIVE = re.compile(r"#filepath|#file\b|#location|#caller_location|#line\b|#this\b|\bcaller_location\b")


def scopes_in_code(layout: Layout) -> bool:
    """Whether a scope directive is written anywhere in the file, such as in code an `#insert` adds: it sets
    the scope of what lands in whichever file holds that code."""
    return any(directive in line for line in layout.lines for directive in SCOPE_DIRECTIVES)


@transform("split")
def split(program: Program, rng: random.Random) -> Program | None:
    """Move some declarations of a file into new files the original `#load`s.

    A file without scope directives only: a `#scope_file` declaration would stop being visible to the
    declarations left behind. One with a file-wide lint suppression is left whole too, as what moves
    out of the file leaves it."""
    def usable(layout):
        return not layout.scoped and not scopes_in_code(layout) and sum(relocatable(layout, k) for k in range(len(layout.chunks))) >= 2
    found = pick_file(program, rng, usable)
    if not found:
        return None
    rel, layout = found
    text = program.read(rel)
    if FILE_SENSITIVE.search(text) or "jailint: allow-file" in text:
        return None
    movable = [k for k in range(len(layout.chunks)) if relocatable(layout, k)]
    if len(movable) < 2:
        return None
    parts = rng.randint(1, min(3, len(movable)))
    assignment = {k: rng.randint(0, parts) for k in movable}  # 0 stays
    if not any(assignment.values()):
        assignment[rng.choice(movable)] = 1
    origins = source_origin(program, rel, layout)
    stem = rel[:-4] if rel.endswith(".jai") else rel
    # What makes a generated file one goes with what moves out of it.
    start = 1 if layout.lines[0].startswith("#!") else 0
    header = layout.lines[start:header_length(layout.lines)]
    new_files: dict[int, tuple[list[str], list]] = {p: ([], []) for p in range(1, parts + 1)}
    lines, origin, cursor = [], [], 0
    for k, c in enumerate(layout.chunks):
        lines += layout.lines[cursor:c.lo]
        origin += origins[cursor:c.lo]
        part = assignment.get(k, 0)
        target = (lines, origin) if part == 0 else new_files[part]
        target[0].extend(layout.lines[c.lo:c.hi + 1])
        target[1].extend(origins[c.lo:c.hi + 1])
        cursor = c.hi + 1
    lines += layout.lines[cursor:]
    origin += origins[cursor:]
    result = program
    loads = []
    for part, (plines, porigin) in new_files.items():
        if not plines:
            continue
        name = f"{stem}__meta_part{part}.jai"
        ptext, porigin = join_lines(header + plines, origins[start:start + len(header)] + porigin)
        result = result.with_file(name, ptext, porigin)
        loads.append(f'#load "{name.rsplit("/", 1)[-1]}";\n')
    if not loads:
        return None
    if lines and not lines[-1].endswith("\n"):
        lines[-1] += "\n"
    origin += [None] * len(loads)
    text, origin = join_lines(lines + loads, origin)
    return result.with_file(rel, text, origin, applied=program.applied + ("split",), order_changed=True, moves_lines=True)


METAPROGRAM = re.compile(r"compiler_create_workspace|add_build_|compiler_begin_intercept|set_build_options|get_build_options|"
                         r'#import\s*\(?\s*"(?:Compiler|Default_Metaprogram|Metaprogram_Plugins|Check|Autorun)"|current_workspace|#compiler')


DIRECTIVE_RUNS = re.compile(r"^\s*#(?:run|assert|poke_name)\b", re.M)


def eager_words(program: Program, files: list[str], rel: str, layout: Layout, moved: set[int]) -> set[str]:
    """The words the program reads before any procedure body runs once the chunks `moved` of `rel` have
    left it: declarations, import arguments and directives read their names when they are reached."""
    starts = line_starts("".join(layout.lines))
    gone = [(starts[layout.chunks[k].lo], starts[layout.chunks[k].hi + 1]) for k in moved]
    words: set[str] = set()
    # A directive that runs code compiles the bodies it reaches before the string is added.
    runs = any(DIRECTIVE_RUNS.search(program.read(f)) for f in files)
    for f in files:
        text = program.read(f)
        sig = significant(lex(text))
        bodies = [] if runs else [(sig[m].start, sig[e].end) for m, e, _ in proc_bodies(text, sig)]
        for t in sig:
            if t.kind != "ident" or any(a <= t.start < b for a, b in bodies):
                continue
            if f == rel and any(a <= t.start < b for a, b in gone):
                continue
            words.add(text[t.start:t.end])
    return words


def settled_moves(program: Program, files: list[str], rel: str, layout: Layout, moved: set[int]) -> set[int]:
    """The chunks of `moved` that nothing reads before the string that declares them is added."""
    moved = set(moved)
    for _ in range(len(moved) + 1):
        words = eager_words(program, files, rel, layout, moved)
        keep = {k for k in moved if not set(layout.chunks[k].names) & words}
        if keep == moved:
            break
        moved = keep
    return moved


@transform("build_string")
def build_string(program: Program, rng: random.Random) -> Program | None:
    """Move some declarations into a string a build program adds with `add_build_string`.

    The program is then compiled through a build program (`Harness`) that adds the string when the
    compiler sends a chosen message: the first file (FILE), the first typechecked procedure
    (TYPECHECKED), or the phase message TYPECHECKED_ALL_WE_CAN (PHASE)."""
    files = program.project_files()
    if any(METAPROGRAM.search(program.read(r)) for r in files) or program.harness:
        return None
    # An `#if` condition at the top level needs its names when it is reached; it does not wait for
    # a string added later.
    early = re.compile(r"\s*#if\s+(?!true\s*\{)")
    if any("pinned" in c.kinds and early.match("".join(layout.lines[c.lo:c.hi + 1]))
           for layout in (analyze(program.read(r)) for r in files) for c in layout.chunks):
        return None

    def usable(layout):
        return not layout.scoped and not scopes_in_code(layout) and any(relocatable(layout, k) and "main" not in c.names for k, c in enumerate(layout.chunks))
    found = pick_file(program, rng, usable)
    if not found:
        return None
    rel, layout = found
    if FILE_SENSITIVE.search(program.read(rel)):
        return None
    movable = [k for k, c in enumerate(layout.chunks) if relocatable(layout, k) and "main" not in c.names]
    moved = set(rng.sample(movable, rng.randint(1, len(movable))))
    moved = settled_moves(program, files, rel, layout, moved)
    if not moved:
        return None
    origins = source_origin(program, rel, layout)
    lines, origin, string_lines, string_origin, cursor = [], [], [], [], 0
    for k, c in enumerate(layout.chunks):
        lines += layout.lines[cursor:c.lo]
        origin += origins[cursor:c.lo]
        if k in moved:
            string_lines += layout.lines[c.lo:c.hi + 1]
            string_origin += origins[c.lo:c.hi + 1]
        else:
            lines += layout.lines[c.lo:c.hi + 1]
            origin += origins[c.lo:c.hi + 1]
        cursor = c.hi + 1
    lines += layout.lines[cursor:]
    origin += origins[cursor:]
    text, origin = join_lines(lines, origin)
    body, body_origin = join_lines(string_lines, string_origin)
    if not body.endswith("\n"):
        body += "\n"
    harness = Harness(rng.choice(["FILE", "TYPECHECKED", "PHASE"]), body, body_origin)
    return program.with_file(rel, text, origin, harness=harness, applied=program.applied + (f"build_string[{harness.message}]",),
                             order_changed=True, moves_lines=True)


@transform("wrap_if")
def wrap_if(program: Program, rng: random.Random) -> Program | None:
    """Wrap neighbouring top-level declarations in `#if true { ... }`.

    A static if has no scope of its own: its declarations belong to the enclosing scope. Imports stay
    out of it: `unused_import` does not report one under an `#if`, where an import is often there for
    a platform or for what it links."""
    def wrappable(layout):
        imports = [any("#import" in line for line in layout.lines[c.lo:c.hi + 1]) for c in layout.chunks]
        return [kept for run in runs_of(layout) for part, group in itertools.groupby(run, lambda k: imports[k])
                if not part and (kept := list(group))]

    def usable(layout):
        # Wrapping adds nesting levels, and the compiler limits how deep code may nest.
        return max_depth(layout.lines) < 200 and bool(wrappable(layout))
    found = pick_file(program, rng, usable)
    if not found:
        return None
    rel, layout = found
    run = rng.choice(wrappable(layout))
    a = rng.randrange(len(run))
    b = min(len(run), a + rng.randint(1, 4))
    first, last = layout.chunks[run[a]], layout.chunks[run[b - 1]]
    depth = rng.randint(1, 2)
    origins = source_origin(program, rel, layout)
    lines = layout.lines[:first.lo] + ["#if true {\n"] * depth + layout.lines[first.lo:last.hi + 1]
    origin = origins[:first.lo] + [None] * depth + origins[first.lo:last.hi + 1]
    if not lines[-1].endswith("\n"):
        lines[-1] += "\n"
    lines += ["}\n"] * depth + layout.lines[last.hi + 1:]
    origin += [None] * depth + origins[last.hi + 1:]
    text, origin = join_lines(lines, origin)
    return program.with_file(rel, text, origin, applied=program.applied + ("wrap_if",), moves_lines=True)


def max_depth(lines: list[str]) -> int:
    depth = deepest = 0
    for line in lines:
        for c in line:
            depth += c in "{(["
            depth -= c in "})]"
            deepest = max(deepest, depth)
    return deepest


def runs_of(layout: Layout) -> list[list[int]]:
    """Chunk indexes of declarations that follow each other with only blank lines between, by segment."""
    runs: list[list[int]] = [[]]
    for k, c in enumerate(layout.chunks):
        if c.movable and c.kinds == {"decl"}:
            runs[-1].append(k)
        elif runs[-1]:
            runs.append([])
    return runs


UNUSED_MODULES = ("Math", "String", "Hash_Table", "Random", "Sort")


@functools.cache
def module_names(module: str) -> frozenset:
    """The names the standard library module `module` declares at the start of a line."""
    stdlib = Path(os.environ.get("JAIC_STDLIB") or ROOT / "stdlib")
    own = [f for f in (stdlib / module).rglob("*.jai") if not {"tests", "examples"} & set(f.parts)]
    sources = [stdlib / f"{module}.jai", *own]
    return frozenset(name for source in sources if source.is_file()
                     for name in re.findall(r"^(\w+)\s*::", source.read_text(encoding="utf-8"), re.MULTILINE))


def unused_declarations(rng: random.Random, text: str, modules, count: int) -> list[str]:
    """Declarations nothing refers to, under names `text` does not contain."""
    out = []
    # An import of a module declaring a name the program mentions is not one nothing uses: the help
    # for a name that does not resolve points at the alias.
    mentioned = set(re.findall(r"\w+", text))
    modules = [m for m in modules if not mentioned & module_names(m)]
    for _ in range(count):
        tag = f"__meta_{rng.randrange(10**8):08d}"
        while tag in text:
            tag += "x"
        kinds = ["proc", "struct", "const", "enum", "poly"] + (["import"] if modules else [])
        kind = rng.choice(kinds)
        # Names inside a declaration are unique too: a module exporting one (`value`) would count an
        # import of it as used.
        a, b, c = f"{tag}_a", f"{tag}_b", f"{tag}_c"
        if kind == "proc":
            out.append(f"{tag} :: ({a}: int, {b}: float64) -> int {{\n    {c} := {a} + cast(int) {b};\n    return {c} * 2;\n}}\n")
        elif kind == "struct":
            out.append(f"{tag} :: struct {{\n    {a}: int;\n    {b}: float64;\n    {c}: string;\n}}\n")
        elif kind == "const":
            out.append(f"{tag} :: {rng.randrange(1000)} + 17;\n")
        elif kind == "enum":
            out.append(f"{tag} :: enum {{\n    {a};\n    {b};\n    {c};\n}}\n")
        elif kind == "poly":
            out.append(f"{tag} :: ({a}: ${b}) -> {b} {{\n    return {a};\n}}\n")
        else:
            out.append(f'{tag} :: #import "{rng.choice(modules)}";\n')
    return out


@transform("add_unused")
def add_unused(program: Program, rng: random.Random, modules=UNUSED_MODULES) -> Program | None:
    """Add declarations, structs, enums, polymorphic procedures and named imports nothing uses.

    Names are unique, so nothing can refer to them or clash with them, and a named import adds no
    unqualified names."""
    files = program.project_files()
    rel = rng.choice(files)
    layout = analyze(program.read(rel))
    gaps = [at for at in [0] + [c.hi + 1 for c in layout.chunks] if at >= first_free_line(layout)]
    at = rng.choice(gaps)
    text_all = "\n".join(program.read(f) for f in files)
    new = unused_declarations(rng, text_all, modules, rng.randint(1, 3))
    origins = source_origin(program, rel, layout)
    block = [line for decl in new for line in decl.splitlines(keepends=True)]
    lines, origin = layout.lines[:at], origins[:at]
    if lines and not lines[-1].endswith("\n"):
        lines[-1] += "\n"
    lines += block + layout.lines[at:]
    origin += [None] * len(block) + origins[at:]
    text, origin = join_lines(lines, origin)
    return program.with_file(rel, text, origin, applied=program.applied + ("add_unused",), moves_lines=True)


def first_free_line(layout) -> int:
    """The first line a new one may go above: the file's header stays first."""
    return header_length(layout.lines)


@transform("comments")
def comments(program: Program, rng: random.Random) -> Program | None:
    """Insert blank lines and comments between lines, anywhere a token does not span the line break."""
    rel = rng.choice(program.project_files())
    text = program.read(rel)
    layout = analyze(text)
    if "#asm" in text or not layout.lines:
        return None
    origins = source_origin(program, rel, layout)
    spots = [i for i in range(first_free_line(layout), len(layout.lines) + 1) if i not in layout.inside]
    count = rng.randint(1, min(8, len(spots)))
    at = sorted(rng.sample(spots, count))
    lines, origin, prev = [], [], 0
    for position in at:
        lines += layout.lines[prev:position]
        origin += origins[prev:position]
        form = rng.choice(["\n", "// meta: unrelated comment\n", "/* meta */\n", "    // meta: indented\n", "\n\n"])
        if lines and not lines[-1].endswith("\n"):
            lines[-1] += "\n"
        added = form.splitlines(keepends=True)
        lines += added
        origin += [None] * len(added)
        prev = position
    lines += layout.lines[prev:]
    origin += origins[prev:]
    out, origin = join_lines(lines, origin)
    return program.with_file(rel, out, origin, applied=program.applied + ("comments",), moves_lines=True)


# Renaming locals.

# Words that start a statement and can be followed by `:` (`for: tree.Walk range ...`): not locals.
STATEMENT_WORDS = {"for", "if", "while", "else", "defer", "return", "using", "push_context", "case", "then", "break", "continue", "remove"}

BLOCKING = {"using", "struct", "enum", "union", "macro", "enum_flags"}
BLOCKING_DIRECTIVES = {"#insert", "#code", "#bake", "#bake_arguments", "#expand", "#asm", "#caller_code", "#procedure_name", "#run_and_insert",
                       "#insert_internal", "#compile_time"}


def proc_bodies(text: str, sig: list[Tok]):
    """(first, last) token index of the braces of each procedure body written at the top level."""
    def s(k):
        return text[sig[k].start:sig[k].end] if 0 <= k < len(sig) else ""

    for item in split_items(text, sig):
        if item.kind != "decl":
            continue
        j = item.first
        while j < len(sig) and s(j) not in ("::", ":=", ";"):
            j += 1
        if s(j) != "::":
            continue
        k = j + 1
        while s(k) in ("inline", "no_inline"):
            k += 1
        if s(k) != "(":
            continue
        depth, m = 0, k
        while m < len(sig):
            if sig[m].kind == "punct":
                depth += s(m) == "("
                depth -= s(m) == ")"
            if depth == 0:
                break
            m += 1
        header_end = m
        while m < len(sig) and not (sig[m].kind == "punct" and s(m) in ("{", ";")):
            m += 1
        if s(m) != "{" or "#expand" in {s(x) for x in range(j, m)}:
            continue
        depth, e = 0, m
        while e < len(sig):
            if sig[e].kind == "punct":
                depth += s(e) == "{"
                depth -= s(e) == "}"
            if depth == 0:
                break
            e += 1
        if e < len(sig):
            yield m, e, header_end


def local_declarations(text: str, sig: list[Tok], lo: int, hi: int):
    """{name: [token index of each declaration]} of locals declared in the body sig[lo..hi]."""
    found: dict[str, list[int]] = {}

    def s(k):
        return text[sig[k].start:sig[k].end] if 0 <= k < len(sig) else ""

    for k in range(lo + 1, hi):
        t = sig[k]
        if t.kind != "ident" or s(k) in STATEMENT_WORDS:
            continue
        prev = s(k - 1) if k > lo else ""
        # `x := ...`, `x : T = ...`, `x, y := ...` at the start of a statement
        if prev in (";", "{", "}") and s(k + 1) in (":=", ":", ","):
            names, m = [k], k + 1
            while s(m) == "," and m + 1 < len(sig) and sig[m + 1].kind == "ident":
                names.append(m + 1)
                m += 2
            if s(m) in (":=", ":"):
                for n in names:
                    found.setdefault(s(n), []).append(n)
        elif prev == "for" or (prev in ("<", "*") and s(k - 2) == "for"):
            m = k
            names = [k]
            while s(m + 1) == "," and m + 2 < len(sig) and sig[m + 2].kind == "ident":
                names.append(m + 2)
                m += 2
            if s(m + 1) == ":":
                for n in names:
                    found.setdefault(s(n), []).append(n)
    return found


def scope_end(text: str, sig: list[Tok], decl: int, hi: int) -> int:
    """Token index of the `}` that ends the scope of the local declared at `decl`."""
    def s(k):
        return text[sig[k].start:sig[k].end] if 0 <= k < len(sig) else ""
    prev = s(decl - 1)
    if prev == "for" or (prev in ("<", "*") and s(decl - 2) == "for") or (prev == "," and any(s(k) == "for" for k in range(max(0, decl - 6), decl))):
        depth, k = 0, decl
        while k < hi:
            t = s(k)
            if sig[k].kind == "punct":
                if t in "([":
                    depth += 1
                elif t in ")]":
                    depth -= 1
                elif t == "{" and depth == 0 and s(k - 1) != ".":
                    break
                elif t == "{":
                    depth += 1
                elif t == "}":
                    depth -= 1
            k += 1
        depth = 0
        while k <= hi:
            t = s(k)
            depth += t == "{"
            depth -= t == "}"
            if depth == 0:
                return k
            k += 1
        return hi
    depth, k = 0, decl
    while k <= hi:
        t = s(k)
        if sig[k].kind == "punct":
            if t == "{":
                depth += 1
            elif t == "}":
                if depth == 0:
                    return k
                depth -= 1
        k += 1
    return hi


def renameable(text: str, sig: list[Tok], lo: int, hi: int, globals_: set[str]) -> dict[str, list[int]]:
    """Locals of the body whose every occurrence lies inside the scope of one of their declarations and
    is a plain use: not a member, a named argument or a field of a literal."""
    words = {text[t.start:t.end] for t in sig[lo:hi + 1]}
    if words & BLOCKING or any(t.kind == "dir" and text[t.start:t.end] in BLOCKING_DIRECTIVES for t in sig[lo:hi + 1]):
        return {}
    if any("`" in text[t.start:t.end] for t in sig[lo:hi + 1] if t.kind == "punct"):
        return {}

    def s(k):
        return text[sig[k].start:sig[k].end] if 0 <= k < len(sig) else ""

    # A macro can read a local through its name in a string (`"%account.id"`).
    quoted = {w for t in sig[lo:hi + 1] if t.kind in ("string", "here") for w in IDENT.findall(text[t.start:t.end])}
    result: dict[str, list[int]] = {}
    for name, decls in local_declarations(text, sig, lo, hi).items():
        if len(name) < 3 or name in globals_ or name in quoted or name.startswith("__meta") or name == "it" or name.startswith("it_"):
            continue
        scopes = [(d, scope_end(text, sig, d, hi)) for d in decls]
        occurrences = [k for k in range(lo, hi + 1) if sig[k].kind == "ident" and s(k) == name]
        ok = True
        for k in occurrences:
            if not any(d <= k <= e for d, e in scopes):
                ok = False
                break
            if s(k - 1) == ".":
                ok = False
                break
            if s(k + 1) == "=" and (s(k - 1) in ("(", ",") or (s(k - 1) == "{" and s(k - 2) == ".")):
                ok = False
                break
        if ok:
            result[name] = occurrences
    return result


def fresh_name(old: str, taken: set[str], rng: random.Random) -> str:
    """A name of the same length as `old` that is not taken, so columns in diagnostics stay put."""
    for _ in range(100):
        body = hashlib.sha1(f"{old}{rng.random()}".encode()).hexdigest()
        # A leading underscore says a local is unused, so only a name that had one gets one.
        candidate = (("_m" if old.startswith("_") else "m") + body)[:len(old)]
        if candidate not in taken:
            return candidate
    raise ValueError("no fresh name")


@transform("rename_locals")
def rename_locals(program: Program, rng: random.Random) -> Program | None:
    """Rename local variables consistently, to names of the same length.

    Only locals every use of which is a plain use inside the declaration's scope, in a procedure that
    inserts no code and declares no types of its own."""
    files = program.project_files()
    rng.shuffle(files)
    all_text = "\n".join(program.read(f) for f in files)
    taken = {m.group() for m in IDENT.finditer(all_text)}
    top_names: set[str] = {"context"}
    if "#scope_caller" in all_text or "Scope" in all_text:
        # A scope value reaches the locals of its procedure by name (`caller.value`).
        top_names |= set(re.findall(r"\.\s*([A-Za-z_][A-Za-z0-9_]*)", all_text))
    top_names |= set(re.findall(r"`\s*([A-Za-z_][A-Za-z0-9_]*)", all_text))  # a macro reads these from its caller
    for f in files:
        for c in analyze(program.read(f)).chunks:
            top_names.update(c.names)
    for rel in files:
        text = program.read(rel)
        sig = significant(lex(text))
        edits: dict[int, str] = {}
        names: dict[str, str] = {}
        bodies = list(proc_bodies(text, sig))
        rng.shuffle(bodies)
        for lo, hi, _ in bodies:
            for name, occurrences in renameable(text, sig, lo, hi, top_names).items():
                if rng.random() < 0.75:
                    try:
                        new = fresh_name(name, taken, rng)
                    except ValueError:
                        continue  # short names have few spellings to pick from
                    taken.add(new)
                    names[new] = name
                    for k in occurrences:
                        edits[k] = new
        if not edits:
            continue
        pieces, cursor = [], 0
        for k in sorted(edits):
            pieces.append(text[cursor:sig[k].start])
            pieces.append(edits[k])
            cursor = sig[k].end
        pieces.append(text[cursor:])
        new_text = "".join(pieces)
        origin = tuple(program.line_origin(rel, i + 1) for i in range(len(new_text.splitlines(keepends=True))))
        return program.with_file(rel, new_text, origin, names={**program.names, **names}, applied=program.applied + ("rename_locals",))
    return None


def open_literal(text: str) -> bool:
    """Whether `text` ends inside a string or a block comment."""
    for t in lex(text):
        piece = text[t.start:t.end]
        if t.kind == "string" and (len(piece) < 2 or not piece.endswith('"')):
            return True
        if t.kind == "comment" and piece.startswith("/*") and not piece.endswith("*/"):
            return True
    return False


def apply(program: Program, names: list[str], rng: random.Random, modules=UNUSED_MODULES) -> Program | None:
    """The program after the named transformations in turn (those that do not apply are skipped);
    None when none applied. `build_string` goes last: it changes how the program is compiled."""
    order = [n for n in names if n != "build_string"] + [n for n in names if n == "build_string"]
    # Text added after a literal or comment that never closes is part of it.
    if any(open_literal(program.read(f)) for f in program.project_files()):
        return None
    result, done = program, 0
    for name in order:
        fn = TRANSFORMS[name]
        step = fn(result, rng, modules) if fn is add_unused else fn(result, rng)
        if step is not None:
            result, done = step, done + 1
    return result if done else None


# The harness for build_string

def harness_source(entry: str, harness: Harness) -> str:
    """A build program that compiles `entry` in a new workspace and adds `harness.text` as a string."""
    tag = "META_STRING_END"
    while tag in harness.text:
        tag += "X"
    condition = {"FILE": "m.kind == .FILE",
                 "TYPECHECKED": "m.kind == .TYPECHECKED",
                 "PHASE": "m.kind == .PHASE && (cast(*Message_Phase) m).phase == .TYPECHECKED_ALL_WE_CAN",
                 None: "false"}[harness.message]
    return f'''#import "Basic";
#import "Compiler";

#run meta_build();

meta_build :: () {{
    w := compiler_create_workspace("meta");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_file(tprint("%{entry}", #filepath), w);
    added := false;
    while true {{
        m := compiler_wait_for_message();
        if !m break;
        if !added && {condition} {{
            add_build_string(META_STRING, w);
            added = true;
        }}
        if m.kind == .COMPLETE break;
    }}
    compiler_end_intercept(w);
}}

META_STRING :: #string {tag}
{harness.text}{tag}
'''


HARNESS_FILE = "__meta_harness.jai"


# Diagnostics

DIAGNOSTIC = re.compile(r"^(?P<file><added string \d+>|<(?:scratch|stdlib)>[^:\n]*?|[^\s:<][^:\n]*?):(?P<line>\d+):(?P<col>\d+): (?P<sev>error|warning|note)(?:\[(?P<code>[^\]]*)\])?: (?P<msg>.*)$")
# The lints the compiler runs (`unused_import`, say) are drawn with a header line and then ` --> file:line:col`.
HEADER = re.compile(r"^(?P<sev>error|warning|note)(?:\[(?P<code>[^\]]*)\])?: (?P<msg>.*)$")
# A line of source in that drawing, which shows the transformed text.
GUTTER = re.compile(r"^\s*\d+ [|+~-]")
ARROW = re.compile(r"^\s*--> (?P<file><added string \d+>|[^\s:][^:\n]*?):(?P<line>\d+):(?P<col>\d+)\s*$")
POSITION = re.compile(r"(?P<file><added string \d+>|(?:<scratch>)?[^\s:'\"(<]+\.jai):(?P<line>\d+)(?::(?P<col>\d+))?")
STRING_FILE = re.compile(r"<added string \d+>")


@dataclass(frozen=True)
class Diag:
    file: str
    line: int
    col: int
    severity: str
    code: str
    text: str


def locate(program: Program, normal: str, line: int):
    """(file, line) of the original for a position in the transformed program, `normal` being the
    file name relative to the root (or `<added string N>`)."""
    if STRING_FILE.fullmatch(normal):
        harness = program.harness
        if harness and 0 < line <= len(harness.origin):
            return harness.origin[line - 1]
        return None
    if normal.startswith("<stdlib>"):
        return normal, line  # no transformation changes the standard library
    return program.line_origin(normal, line)


def unrename(text: str, names: dict) -> str:
    for new, old in names.items():
        text = re.sub(rf"(?<![A-Za-z0-9_]){re.escape(new)}(?![A-Za-z0-9_])", old, text)
    return text


def map_text(program: Program, text: str, normalize) -> str:
    """`text` with every `file:line[:col]` position and renamed local mapped back to the original."""
    def position(m):
        origin = locate(program, normalize(m.group("file")), int(m.group("line")))
        col = f":{m.group('col')}" if m.group("col") else ""
        if origin is None:
            return f"<added>:{normalize(m.group('file'))}:{m.group('line')}{col}"
        return f"{origin[0]}:{origin[1]}{col}"
    # A message that names the file it searched (`file `x.jai``) names a different file once a file is split.
    text = re.sub(r"file `[^`]*`", "file `_`", POSITION.sub(position, text))
    return unrename(text, program.names)


def parse_diagnostics(program: Program, stderr: str, normalize) -> list[Diag]:
    """The diagnostics in `stderr`, positions mapped back to the original program. Lines of source and
    carets are left out (they show the transformed text); `help:` lines belong to the diagnostic."""
    out: list[Diag] = []
    extra: list[str] = []

    def flush():
        if extra and out:
            last = out[-1]
            out[-1] = replace(last, text=last.text + "\n" + "\n".join(extra))
        extra.clear()

    header = None
    for line in stderr.splitlines():
        m = DIAGNOSTIC.match(line)
        arrow = ARROW.match(line) if header else None
        if arrow:
            flush()
            file = normalize(arrow.group("file"))
            origin = locate(program, file, int(arrow.group("line")))
            where = origin if origin else (f"<added>:{file}", int(arrow.group("line")))
            out.append(Diag(where[0], where[1], int(arrow.group("col")), header.group("sev"), header.group("code") or "",
                            map_text(program, header.group("msg"), normalize)))
            header = None
            continue
        header = None
        if m:
            flush()
            file = normalize(m.group("file"))
            origin = locate(program, file, int(m.group("line")))
            where = origin if origin else (f"<added>:{file}", int(m.group("line")))
            out.append(Diag(where[0], where[1], int(m.group("col")), m.group("sev"), m.group("code") or "",
                            map_text(program, m.group("msg"), normalize)))
        elif HEADER.match(line):
            header = HEADER.match(line)
        elif line and not line[0].isspace() and out and not GUTTER.match(line):
            extra.append(map_text(program, line, normalize))
    flush()
    return out


@dataclass
class Digest:
    """What a run is compared by."""
    status: str  # `exit N`, `timeout`, `crash` ...
    diagnostics: list
    stdout: str
    stderr: str


CRASH = re.compile(r"panicked at|internal compiler error|stack overflow|SIGSEGV|segmentation fault|thread '.*' panicked|assertion failed", re.IGNORECASE)


def program_stderr(stderr: str) -> str:
    """What a run wrote to stderr besides the compiler's diagnostics (blocks of lines apart by blank lines whose
    first line is one), which the check of the same program is compared by."""
    blocks = re.split(r"\n\s*\n", stderr.strip("\n"))
    return "\n\n".join(b for b in blocks if b.strip() and not (DIAGNOSTIC.match(b.splitlines()[0]) or HEADER.match(b.splitlines()[0])))


def digest(program: Program, code, stdout: str, stderr: str, normalize, run: bool) -> Digest:
    if code in ("timeout", "memory"):
        status = str(code)
    elif isinstance(code, int) and code < 0 or CRASH.search(stderr):
        status = "crash"
    else:
        status = f"exit {code}"
    mapped = map_text(program, program_stderr(stderr), normalize) if run else ""
    return Digest(status, parse_diagnostics(program, stderr, normalize), map_text(program, stdout, normalize), mapped)


def differences(base: Digest, variant: Digest, program: Program, run: bool) -> list[tuple[str, str, bool]]:
    """(class, detail, hard) for each way the variant's result differs from the base's.

    `hard` is false when the difference is only which of several errors came first after declarations
    moved (the order errors are found in follows the order of the source)."""
    found = []
    if variant.status == "crash" and base.status != "crash":
        found.append(("crash", f"{variant.status}", True))
    if base.status != variant.status:
        errors = [d for d in variant.diagnostics if d.severity == "error"]
        why = f": {errors[0].file}:{errors[0].line}: {errors[0].code}: {errors[0].text.splitlines()[0][:140]}" if errors else ""
        found.append(("status", f"{base.status} -> {variant.status}{why}", True))
    else:
        failing = base.status != "exit 0"
        left, right = base.diagnostics, variant.diagnostics
        # A lint about text a transformation added (the unused import `add_unused` writes) is expected.
        right = [d for d in right if not (d.severity == "warning" and d.file.startswith("<added>:"))]
        if "add_unused" in program.applied:
            # A file with a polymorphic body nothing instantiated reports no unused import (it cannot
            # tell what the body uses), so adding such a procedure changes that one lint by design.
            left = [d for d in left if d.code != "unused_import"]
            right = [d for d in right if d.code != "unused_import"]
        if program.harness and program.harness.text:
            # The lint rules judge files, not strings a build program adds: a warning about what moved
            # into the string may be missing, and an `allow` comment left in the file may have nothing to allow.
            moved = set(program.harness.origin)
            left = [d for d in left if d.code != "unused_suppression"
                    and (d.severity != "warning" or (d.file, d.line) not in moved or d in right)]
            right = [d for d in right if d.code != "unused_suppression"]
        if program.order_changed:
            left, right = sorted(left, key=repr), sorted(right, key=repr)
        if left != right:
            # Several errors in one program: the one reported first follows the order of the source.
            soft = failing and program.order_changed and not run
            found.append(("diagnostics", diag_detail(base.diagnostics, variant.diagnostics), not soft))
    out_a, out_b = base.stdout, variant.stdout
    if program.order_changed and not run:
        out_a, out_b = "\n".join(sorted(out_a.splitlines())), "\n".join(sorted(out_b.splitlines()))
    if out_a != out_b:
        found.append(("output", first_difference(out_a, out_b), True))
    if run and base.stderr != variant.stderr and base.status != "exit 0":
        found.append(("output", "stderr: " + first_difference(base.stderr, variant.stderr), True))
    return found


def first_difference(a: str, b: str) -> str:
    x, y = a.splitlines(), b.splitlines()
    for i in range(max(len(x), len(y))):
        p, q = (x[i] if i < len(x) else "<end>"), (y[i] if i < len(y) else "<end>")
        if p != q:
            return f"line {i + 1}: {p[:160]!r} -> {q[:160]!r}"
    return "differs"


def diag_detail(a: list, b: list) -> str:
    only_a = [d for d in a if d not in b]
    only_b = [d for d in b if d not in a]
    def fmt(d):
        return f"{d.file}:{d.line}:{d.col}: {d.severity}[{d.code}]: {d.text.splitlines()[0][:120]}"

    parts = [f"- {fmt(d)}" for d in only_a[:3]] + [f"+ {fmt(d)}" for d in only_b[:3]]
    return "; ".join(parts) or f"order differs ({len(a)} diagnostics)"


LOCATION_SENSITIVE = re.compile(r"#location|#caller_location|#line\b|#file\b|#filepath|get_stack_trace|stack_trace|Source_Code_Location")


def run_comparable(program: Program, original_text: str) -> bool:
    """Whether the run output of the program can be compared: it does not print where it is."""
    return not (program.moves_lines and LOCATION_SENSITIVE.search(original_text))
