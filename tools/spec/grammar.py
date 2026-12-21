"""Find claims whose code a speech transcript or OCR garbled, by asking the jaic parser.

Transcripts turn `{` and `}` into `(` and `)` (`Foo :: struct (` ... `)`) and so state forms the language does not
have. A claim is garbled when its code does not parse, neither as declarations nor inside a procedure body, but does parse once
the block brackets are read as braces. `rejected_claims.json` lists them; `usable` in `sections.py` leaves them out.

    python3 tools/spec/grammar.py --jaic PATH [--claims DIR] [--out FILE]

Parsing goes through `jaic -check`, which reports syntax errors as `error[parse-...]`. Code that runs at compile
time (`#run`, `#insert`, ...) is not checked. Needs `JAIC_STDLIB` pointing at the standard library.
"""
from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from sources import claims as claim_files
from spec.sections import REJECTED_PATH

BATCH = 150
PARSE_ERROR = re.compile(r"error\[parse-[\w-]+\]: ([^\n]*)")
# a source cut off in the middle of a block is a fragment, not another grammar
FRAGMENT = re.compile(r"found end of file|found `\}`$")
# code that runs at compile time is never given to the compiler here, even to be checked
RUNS_CODE = re.compile(r"#(run|insert|compiler|import|load|asm|foreign_system_library)\b")
WORKERS = 4
# a claim that states the garbled form in words: a struct whose fields follow `(`, or a body in parentheses
PAREN_BLOCK_CLAIM = re.compile(r"\b(?:struct|enum|union) \((?:\.\.\.\))?`|\bbody in parentheses|\bparenthesized body", re.I)


# `defer (a; b;)`: a statement list in parentheses after a keyword that takes a block
INLINE_BLOCK = re.compile(r"^(\s*(?:defer|if|else|for|while|#if|#run)\b[^(]*)\((.*;\s*)\)\s*$")


def block_braces(code: str) -> str:
    """The code with block brackets read as braces: a line ending in `(` or `[` opens a block, a line holding only
    `)` or `]` closes one. Example: `struct (\\n a: int;\\n)` becomes `struct {\\n a: int;\\n}`."""
    out = []
    for line in code.split("\n"):
        stripped = line.strip()
        if stripped in (")", "]", ");", "];"):
            line = line.replace(")", "}").replace("]", "}")
        elif stripped.endswith(("(", "[")) and not stripped.endswith(("((", "[[")):
            line = line[: len(line.rstrip()) - 1] + "{"
        else:
            line = INLINE_BLOCK.sub(r"\1{\2}", line)
        out.append(line)
    return "\n".join(out)


def wrapped(code: str) -> str:
    """The code as a procedure body, for statements that are not declarations."""
    return "main :: () {\n" + code + "\n}\n"


def parse_error(jaic: str, text: str) -> str | None:
    """The parser's first message for `text`, or None when it parses. Names that do not resolve are not reported.
    Example: `defer (a; b;)` gives "expected `)` to close the parenthesized expression, found `;`"."""
    with tempfile.TemporaryDirectory(prefix="grammar-") as tmp:
        path = Path(tmp, "snippet.jai")
        path.write_text(text, encoding="utf-8")
        run = subprocess.run([jaic, "-check", str(path)], capture_output=True, text=True, timeout=120, encoding="utf-8")
    found = PARSE_ERROR.search(run.stdout + run.stderr)
    return found.group(1) if found else None


def rejected(jaic: str, code: str) -> str | None:
    """The parser's message when `code` fails as a declaration list and as a procedure body, else None. A source
    cut off in the middle of a block does not count."""
    notes = [parse_error(jaic, code + "\n"), parse_error(jaic, wrapped(code))]
    if None in notes or any(FRAGMENT.search(n) for n in notes):
        return None
    return notes[0]


def garbled(claims: list[dict], jaic: str) -> dict[str, str]:
    """Claim id -> why, for each claim whose code the parser rejects but accepts with block brackets as braces."""
    candidates = {c["id"]: c["code"] for c in claims
                  if c.get("code") and c["kind"] != "module_api" and not RUNS_CODE.search(c["code"])
                  and block_braces(c["code"]) != c["code"]}

    def judge(item: tuple[str, str]) -> tuple[str, str | None]:
        cid, code = item
        note = rejected(jaic, code)
        return cid, note if note and rejected(jaic, block_braces(code)) is None else None

    with ThreadPoolExecutor(WORKERS) as pool:
        found = {cid: f"code parses only with braces for blocks ({note})" for cid, note in pool.map(judge, candidates.items()) if note}
    found.update({c["id"]: "states a block in parentheses" for c in claims if PAREN_BLOCK_CLAIM.search(c["claim"])})
    return found


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--jaic", required=True)
    ap.add_argument("--claims", type=Path)
    ap.add_argument("--sources", type=Path, default=Path(os.environ["JACKET_SOURCES"]) if os.environ.get("JACKET_SOURCES") else None)
    ap.add_argument("--out", type=Path, default=REJECTED_PATH)
    args = ap.parse_args()
    claims_dir = args.claims or args.sources / "claims"
    claims = claim_files.load_claims(claims_dir, claim_files.load_dates(args.sources))
    found = garbled(claims, args.jaic)
    args.out.write_text(json.dumps(dict(sorted(found.items())), indent=1) + "\n", encoding="utf-8")
    print(f"{len(found)} of {len(claims)} claims garbled", file=sys.stderr)


if __name__ == "__main__":
    main()
