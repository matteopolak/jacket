"""Choose, for each public standard-library declaration, the public code that uses it.

Two kinds of evidence are merged:

  compiler  `jaic -check -emit_references` over a project (tools/corpus/stdlib_references.py): the
            declaration a name resolved to, so overloads, aliases and shadowing are settled.
  token     the text audit of every project, which pairs a name with the modules the file imports.
            It also covers projects that do not check.

Compiler evidence wins: up to `LIMIT` repositories are taken from it first, then the token audit
fills what is left, from other repositories. Within a kind the order is non-forks, then the most
recently pushed repository, then the repository's URL. A repository that holds a vendored copy of
standard-library modules (the audit's `vendored-repos.json`) is left out of both.

    declarations = {("Math", "Vector3"), ...}
    chosen = merge(declarations, compiler_rows, token_rows, info, vendored)
    chosen[("Math", "Vector3")]    # [Cite(url=..., commit=..., path=..., line=..., via="compiler"), ...]
"""
from __future__ import annotations

from collections import defaultdict
from dataclasses import dataclass
from typing import Callable, Iterable

LIMIT = 3
MEMBER_KINDS = {"field", "enum value"}
# Paths under these names are tests or examples: a use there says less about the API than a real one.
WEAK_PARTS = {"test", "tests", "example", "examples", "bench", "benchmarks"}
# Text a citation's path may not hold: the `Sources:` line is `[@key, path:line]`.
UNSAFE_PATH = set(" ,[]")


@dataclass(frozen=True)
class Cite:
    url: str
    commit: str
    path: str
    line: int
    via: str


def normalize_url(url: str) -> str:
    url = url.strip().rstrip("/")
    if url.endswith(".git"):
        url = url[:-4]
    return url.lower()


def weak(path: str) -> bool:
    return any(part.lower() in WEAK_PARTS for part in path.split("/")[:-1])


def usable(cite: Cite) -> bool:
    return bool(cite.commit) and bool(cite.path) and cite.line > 0 and not (UNSAFE_PATH & set(cite.path))


def declaration_of(module: str, name: str, kind: str, declarations: set[tuple[str, str]],
                   by_symbol: dict[str, set[str]]) -> tuple[str, str] | None:
    """The public declaration a compiler reference stands for. `name` is `Owner.member` for a field or
    enum value, which counts for its owner. A declaration found in an `internal/` module (the
    standard library's own folders) belongs to the one public module that exports a declaration
    of that name; none or several: unknown."""
    top = name.split(".")[0]
    if (module, top) in declarations:
        return (module, top)
    if module.startswith("internal/") or module == "prelude" or kind in MEMBER_KINDS:
        owners = by_symbol.get(top, set())
        if len(owners) == 1:
            return (next(iter(owners)), top)
    return None


def compiler_cites(rows: Iterable[dict], declarations: set[tuple[str, str]], vendored: set[str]) -> dict[tuple[str, str], list[Cite]]:
    by_symbol: dict[str, set[str]] = defaultdict(set)
    for module, symbol in declarations:
        by_symbol[symbol].add(module)
    found: dict[tuple[str, str], list[Cite]] = defaultdict(list)
    for row in rows:
        if normalize_url(row["url"]) in vendored:
            continue
        api = declaration_of(row["module"], row["name"], row["kind"], declarations, by_symbol)
        if api is None:
            continue
        cite = Cite(row["url"], row["commit"] or "", row["file"], row["line"], "compiler")
        if usable(cite):
            found[api].append(cite)
    return found


def token_cites(rows: Iterable[dict], declarations: set[tuple[str, str]], vendored: set[str]) -> dict[tuple[str, str], list[Cite]]:
    found: dict[tuple[str, str], list[Cite]] = defaultdict(list)
    for row in rows:
        api = (row["module"], row["name"])
        if api not in declarations:
            continue
        for c in row.get("citations", []):
            if normalize_url(c["repo"]) in vendored:
                continue
            cite = Cite(c["repo"], c["commit"] or "", c["path"], c["line"], "token")
            if usable(cite):
                found[api].append(cite)
    return found


def per_repository(cites: list[Cite]) -> list[Cite]:
    """The best use in each repository: outside tests and examples, then the first by path and line."""
    best: dict[str, Cite] = {}
    for cite in sorted(cites, key=lambda c: (weak(c.path), c.path, c.line)):
        best.setdefault(normalize_url(cite.url), cite)
    return list(best.values())


def ranked(cites: list[Cite], info: Callable[[str], tuple[bool, str]]) -> list[Cite]:
    """Non-forks first, then the most recently pushed, then by URL."""
    by_url = sorted(cites, key=lambda c: normalize_url(c.url))
    by_date = sorted(by_url, key=lambda c: info(c.url)[1], reverse=True)
    return sorted(by_date, key=lambda c: info(c.url)[0])


def choose(compiler: list[Cite], token: list[Cite], info: Callable[[str], tuple[bool, str]], limit: int = LIMIT) -> list[Cite]:
    chosen = ranked(per_repository(compiler), info)[:limit]
    taken = {normalize_url(c.url) for c in chosen}
    rest = [c for c in per_repository(token) if normalize_url(c.url) not in taken]
    return chosen + ranked(rest, info)[: limit - len(chosen)]


def merge(declarations: set[tuple[str, str]], compiler_rows: Iterable[dict], token_rows: Iterable[dict],
          info: Callable[[str], tuple[bool, str]], vendored: set[str], limit: int = LIMIT) -> dict[tuple[str, str], list[Cite]]:
    """The chosen citations of every declaration that has any. `info(url)` is (is a fork, last push)."""
    from_compiler = compiler_cites(compiler_rows, declarations, vendored)
    from_tokens = token_cites(token_rows, declarations, vendored)
    out = {}
    for api in sorted(set(from_compiler) | set(from_tokens)):
        chosen = choose(from_compiler.get(api, []), from_tokens.get(api, []), info, limit)
        if chosen:
            out[api] = chosen
    return out
