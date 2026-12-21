#!/usr/bin/env python3
"""Turn the code evidence of `code_evidence.toml` into claims the spec writer reads.

    python3 tools/spec/code_claims.py --repos "$JACKET_SOURCES/repos/github" --out "$JACKET_SOURCES/claims/code" \\
        [--tree owner/repo=DIR ...]

An evidence entry says what one line of public code shows about the language:

    [[evidence]]
    repo = "ivo-balbaert/the_way_to_jai"      # a key of docs/sources/keys.json: the repository at its pinned commit
    path = "src/example.jai"
    line = 10                                  # the line (or first of `lines`) the claim is about
    subject = "integer division"               # picks the section (tools/spec/sections.toml)
    claim = "The quotient of two integers is truncated: `8 / 3` prints 2."
    quote = 'print("8 / 3 is %\\n", 8 / 3);'    # text that must be on that line
    code = ["print(\\"8 / 3 is %\\\\n\\", 8 / 3);"]  # optional: the example lines the page may show
    how = "stated"                             # or "run"
    result = "// => 8 / 3 is 2"                # stated: the text the code gives for the result (must be in the file)

`how = "stated"` means the file itself gives the result, in a comment or an output block next to the code. `how =
"run"` means the file has the expression but not its value: the entry names a `program` (a few lines that import
nothing from the repository, built from the expression as written there) and the `output` that tools/bench's sandbox
printed when jaic ran it. The claim then says the expression, as written at that line, evaluates to that output;
`--check-runs` runs every such program again through `jaic` and fails when an output differs.

Every entry is checked against the repository's files: `quote` must occur on the line, and a stated `result` must
occur in the file. The repository is read from `--repos/<owner>--<repo>` or from a `--tree key=DIR` given for a
repository that is not kept there. Claims are written to `<out>/<owner>--<repo>.jsonl` in the form of
tools/sources/claims.py (category `code`), with `cite.source_id` the id of `docs/sources/keys.json` and `cite.line`
`path:line`. `--page docs/spec/expressions/precedence.md` writes the table of groupings that the entries' `binds`
pairs show, each row with the code that shows it.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.repo import ROOT

EVIDENCE = Path(__file__).with_name("code_evidence.toml")
KEYS = ROOT / "docs/sources/keys.json"
HOWS = ("stated", "run")


class EvidenceError(Exception):
    """An entry that the repository's files do not bear out."""


def pinned(keys: dict[str, str]) -> dict[str, str]:
    """Source id (`<URL>@<commit>`) of each key."""
    return {key: sid for sid, key in keys.items()}


def checkout(key: str, url: str, repos: Path, trees: dict[str, Path]) -> Path:
    if key in trees:
        return trees[key]
    owner, repo = url.removeprefix("https://github.com/").split("/")[:2]
    for name in (f"{owner}--{repo}", f"{owner.lower()}--{repo.lower()}"):
        if (repos / name).is_dir():
            return repos / name
    for candidate in repos.iterdir():
        if candidate.name.lower() == f"{owner}--{repo}".lower():
            return candidate
    raise EvidenceError(f"{key}: no checkout under {repos} and no --tree {key}=DIR")


def validate(entry: dict, root: Path) -> list[str]:
    """What is wrong with `entry` given the files under `root`, as a list of sentences."""
    where = f"{entry.get('repo')}:{entry.get('path')}:{entry.get('line')}"
    problems = []
    for field in ("repo", "path", "line", "subject", "claim", "quote", "how"):
        if field not in entry:
            problems.append(f"{where}: missing `{field}`")
    if problems:
        return problems
    if entry["how"] not in HOWS:
        problems.append(f"{where}: `how` is one of {', '.join(HOWS)}")
    path = root / entry["path"]
    if not path.is_file():
        return [*problems, f"{where}: no such file"]
    text = path.read_text(encoding="utf-8", errors="replace")
    lines = text.splitlines()
    if not 1 <= entry["line"] <= len(lines):
        return [*problems, f"{where}: the file has {len(lines)} lines"]
    last = entry.get("last_line", entry["line"])
    span = "\n".join(lines[entry["line"] - 1:last])
    if " ".join(entry["quote"].split()) not in " ".join(span.split()):
        problems.append(f"{where}: the quote is not on that line: {entry['quote']!r}")
    for code_line in entry.get("code", []):
        if " ".join(code_line.split()) not in " ".join(text.split()):
            problems.append(f"{where}: example line is not in the file: {code_line!r}")
    if entry["how"] == "stated":
        if "result" not in entry:
            problems.append(f"{where}: a stated entry needs `result`")
        elif " ".join(entry["result"].split()) not in " ".join(text.split()):
            problems.append(f"{where}: the result text is not in the file: {entry['result']!r}")
    elif not entry.get("program") or "output" not in entry:
        problems.append(f"{where}: a run entry needs `program` and `output`")
    return problems


def claim_of(entry: dict, sid: str, url: str, commit: str) -> dict:
    cite_line = f"{entry['path']}:{entry['line']}"
    body = {"kind": entry.get("kind", "semantics"), "subject": entry["subject"], "claim": entry["claim"],
            "confidence": entry.get("confidence", "high"), "quote": entry["quote"]}
    if entry.get("code"):
        body["code"] = "\n".join(entry["code"])
    body["cite"] = {"source": "code", "source_id": sid, "title": entry["path"], "line": cite_line,
                    "url": f"{url}/blob/{commit}/{entry['path']}#L{entry['line']}", "date": entry.get("date", ""),
                    "author": ""}
    body["id"] = hashlib.sha256(f"{sid}\0{cite_line}\0{entry['claim']}".encode()).hexdigest()[:12]
    return body


def build(entries: list[dict], keys: dict[str, str], repos: Path, trees: dict[str, Path]) -> dict[str, list[dict]]:
    """The claims by `owner--repo` file name; raises `EvidenceError` listing every entry that does not hold."""
    by_key = pinned(keys)
    out: dict[str, list[dict]] = {}
    problems: list[str] = []
    for entry in entries:
        key = entry.get("repo", "")
        if key not in by_key:
            problems.append(f"{key}: not a pinned repository of docs/sources/keys.json")
            continue
        sid = by_key[key]
        url, commit = sid.rsplit("@", 1)
        try:
            root = checkout(key, url, repos, trees)
        except EvidenceError as error:
            problems.append(str(error))
            continue
        found = validate(entry, root)
        problems += found
        if not found:
            out.setdefault(key.replace("/", "--"), []).append(claim_of(entry, sid, url, commit))
    if problems:
        raise EvidenceError("\n".join(problems))
    return out


def cell(operator: str) -> str:
    """An operator as a table cell: inline code with each `|` escaped."""
    return "`" + operator.replace("|", "\\|") + "`"


def precedence_page(entries: list[dict], keys: dict[str, str]) -> str:
    """The page of operator groupings: one row per pair `binds = [tighter, looser]` of the entries, with the code that
    shows it. A row is in the order the pair first appears; the references are in the numbered form of the spec."""
    from toolkit.specdoc.citations import to_numbered

    by_key = pinned(keys)
    rows: dict[tuple[str, str], list[str]] = {}
    for entry in entries:
        for tighter, looser in entry.get("binds", []):
            cite = f"[@{entry['repo']}, {entry['path']}:{entry['line']}]"
            if entry["repo"] not in by_key:
                raise EvidenceError(f"{entry['repo']}: not a pinned repository of docs/sources/keys.json")
            rows.setdefault((tighter, looser), []).append(cite)
    lines = ["# Operator precedence", "",
             "Which binary operator takes its operands before which, for each pair that public code shows.", "",
             "## Grouping", "",
             "| Binds tighter | Binds looser | Shown by |", "| --- | --- | --- |"]
    for (tighter, looser), cites in rows.items():
        lines.append(f"| {cell(tighter)} | {cell(looser)} | {''.join(cites)} |")
    return to_numbered("\n".join(lines) + "\n")


def check_runs(entries: list[dict], jaic: str) -> list[str]:
    """Run every `run` entry's program with `jaic` and report the ones whose output differs. Use inside the
    tools/bench sandbox: the programs import nothing from a repository."""
    problems = []
    for entry in entries:
        if entry.get("how") != "run":
            continue
        with tempfile.TemporaryDirectory() as folder:
            source = Path(folder) / "main.jai"
            source.write_text(entry["program"], encoding="utf-8")
            run = subprocess.run([jaic, "-interp", str(source)], capture_output=True, text=True, cwd=folder, timeout=120,
                                 encoding="utf-8")
        got = run.stdout.strip()
        if got != entry["output"].strip():
            problems.append(f"{entry['repo']}:{entry['path']}:{entry['line']}: expected {entry['output']!r}, got {got!r}")
    return problems


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--repos", type=Path, required=True)
    ap.add_argument("--out", type=Path, help="write the claims here; without it only check")
    ap.add_argument("--tree", action="append", default=[], metavar="KEY=DIR")
    ap.add_argument("--evidence", type=Path, default=EVIDENCE)
    ap.add_argument("--check-runs", metavar="JAIC")
    ap.add_argument("--page", type=Path, help="also write the operator precedence page here")
    args = ap.parse_args()
    entries = tomllib.loads(args.evidence.read_text(encoding="utf-8"))["evidence"]
    trees = {key: Path(folder) for key, _, folder in (t.partition("=") for t in args.tree)}
    keys = json.loads(KEYS.read_text(encoding="utf-8"))
    try:
        claims = build(entries, keys, args.repos, trees)
    except EvidenceError as error:
        print(error, file=sys.stderr)
        return 1
    if args.check_runs:
        problems = check_runs(entries, args.check_runs)
        if problems:
            print("\n".join(problems), file=sys.stderr)
            return 1
    if args.out:
        args.out.mkdir(parents=True, exist_ok=True)
        for old in args.out.glob("*.jsonl"):
            old.unlink()
        for name, rows in claims.items():
            (args.out / f"{name}.jsonl").write_text(
                "".join(json.dumps(r, ensure_ascii=False, sort_keys=True) + "\n" for r in rows), encoding="utf-8")
    if args.page:
        args.page.write_text(precedence_page(entries, keys), encoding="utf-8")
    print(f"{sum(map(len, claims.values()))} claims from {len(claims)} repositories", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
