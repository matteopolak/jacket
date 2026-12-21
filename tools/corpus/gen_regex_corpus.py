#!/usr/bin/env python3
"""Writes `target/regex-differential/differential_cases.jai`: random patterns and texts, with what Rust's
regex crate matches for each (via tools/corpus/regex_rust, which this builds with the pinned
`Cargo.lock`). The Jai test checks that Extensions/Regex finds the same matches and capture spans.
`jacket test` runs this before it builds the Regex tests. It needs `cargo` (https://rustup.rs). See
docs/extensions/regex.md.

    python3 tools/corpus/gen_regex_corpus.py
    python3 tools/corpus/gen_regex_corpus.py --regex-rust PATH   # use a built regex-rust instead
"""


import argparse
import json
import random
import shutil
import subprocess
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.repo import ROOT
from repo_output import output_dir

REFERENCE = ROOT / "tools/corpus/regex_rust"


def output_file():
    return output_dir("regex-differential") / "differential_cases.jai"


def build_reference():
    """Builds the reference program from its pinned lock file and returns it."""
    if shutil.which("cargo") is None:
        sys.exit("gen_regex_corpus.py: `cargo` is not installed, and the Regex differential tests build Rust's regex crate "
                 "to make their expected values. Install Rust from https://rustup.rs (or `apt install cargo`), then run again.")
    target = output_dir("regex-differential", "regex-rust-build")
    # With CARGO_BUILD_TARGET set the program is under `release/` of a folder named for that target, so cargo says where it put it.
    built = subprocess.run(["cargo", "build", "--release", "--locked", "--quiet", "--message-format=json-render-diagnostics",
                            "--manifest-path", str(REFERENCE / "Cargo.toml"), "--target-dir", str(target)],
                           stdout=subprocess.PIPE, text=True, check=True, encoding="utf-8")
    for line in built.stdout.splitlines():
        message = json.loads(line)
        if message.get("reason") == "compiler-artifact" and message.get("executable"):
            return Path(message["executable"])
    sys.exit("gen_regex_corpus.py: cargo built the regex-rust reference but reported no program.")


ATOMS = [
    "a",
    "b",
    "c",
    "ab",
    "\\d",
    "\\w",
    "\\s",
    "\\W",
    ".",
    "[a-c]",
    "[^ab]",
    "\\b",
    "\\B",
    "^",
    "$",
    "(?m:^)",
    "(?m:$)",
    "é",
    "α",
    "\\p{Greek}",
    "[[:alpha:]]",
    "\\x41",
    "(?i:A)",
    "(?i)b",
    "[a-z&&[^c]]",
    "\\<",
    "\\>",
    "\\b{start}",
    "\\b{end}",
    "\\A",
    "\\z",
    "(?s:.)",
    "(?-u:\\w)",
    "(?-u:\\b)",
    "x",
    "\\n",
    "[\\d--5]",
    "[a~~b]",
    "(?U)a+",
    "\\pL",
]
WIDE_ATOMS = [
    "(?i)σ",
    "(?i)k",
    "(?i)ſ",
    "(?i)[a-zσ]",
    "(?i)[^k]",
    "(?i)\\w",
    "(?i)\\p{Lu}",
    "(?x) a b # c\n",
    "(?x)[a b]",
    "(?mR)^",
    "(?mR)$",
    "(?R).",
    "\\p{Lu}",
    "\\P{Ll}",
    "[[:^digit:]]",
    "\\u{3b1}",
    "[\\p{Greek}&&\\p{Ll}]",
    "\\p{scx=Greek}",
    "\\p{gc=Nd}",
    "\\pN",
    "(?i)ǅ",
    "(?i)[ǆ-ǈ]",
    "[\\x00-\\x7f]",
    "(?-u:[\\x00-\\x7f])",
    "[^\\s\\d]",
    "(?i:Ω)",
    "(?is).",
    "(?U)a*?",
    "(?i)ß",
    "\\b{start-half}",
    "\\b{end-half}",
    "(?m)$",
    "(?m)^",
    "[\\[\\]]",
    "\\.",
    "a{0}",
    "(a|)+",
    "(|a)*",
    "(?:a?)*",
    "()",
]
# Patterns that must not compile.
BAD = [
    "(?<",
    "a{2,1}",
    "\\1",
    "[z-a]",
    "(?P<n>a)(?P<n>b)",
    "\\p{Bogus}",
    "(?:",
    "a**",
    "[a-\\d]",
    "\\k",
    "a{,2}",
    "(?=a)",
    "x{10001}",
]
TEXT = list("aabbcc  xX\n-1259_") + ["é", "α", "β", "Ω", "\r"]
WIDE_TEXT = [
    "K",
    "k",
    "\u212a",
    "σ",
    "ς",
    "Σ",
    "ſ",
    "s",
    "S",
    "ǅ",
    "ǆ",
    "Ǆ",
    "ß",
    "ẞ",
    "ω",
    "٣",
    "\t",
    "#",
    "[",
    "]",
    ".",
]


def pattern(rng, atoms, depth=0):
    r = rng.random()
    if depth > 3 or r < 0.3:
        return rng.choice(atoms)
    def sub():
        return pattern(rng, atoms, depth + 1)
    if r < 0.5:
        return sub() + sub()
    if r < 0.6:
        return sub() + "|" + sub()
    if r < 0.75:
        return "(" + sub() + ")"
    if r < 0.8:
        return "(?<n%d>" % rng.randint(0, 999) + sub() + ")"
    if r < 0.85:
        return "(?:" + sub() + ")" + rng.choice(["*", "+", "?", "*?", "+?", "??"])
    return (
        "("
        + sub()
        + ")"
        + rng.choice(["*", "+", "?", "{2}", "{1,3}", "{0,2}?", "{2,}", "*?", "+?"])
    )


def cases():
    rng = random.Random(20261011)
    out = []
    for _ in range(150):
        out.append(
            (
                pattern(rng, ATOMS),
                "".join(rng.choice(TEXT) for _ in range(rng.randint(0, 14))),
            )
        )
    atoms, chars = ATOMS + WIDE_ATOMS * 2, TEXT + WIDE_TEXT
    for i in range(150):
        size = rng.randint(100, 300) if i % 10 == 0 else rng.randint(0, 14)
        out.append(
            (pattern(rng, atoms), "".join(rng.choice(chars) for _ in range(size)))
        )
    for bad in BAD:
        out.append((bad, "a"))
    return out


def jai_string(s):
    escapes = {"\\": "\\\\", '"': '\\"', "\n": "\\n", "\r": "\\r", "\t": "\\t"}
    return '"' + "".join(escapes.get(c, c) for c in s) + '"'


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--regex-rust", help="a built tools/corpus/regex_rust binary; without it one is built"
    )
    args = parser.parse_args()
    reference = args.regex_rust or build_reference()
    all_cases = cases()
    lines = "".join(
        p.encode().hex() + "\t" + t.encode().hex() + "\n" for p, t in all_cases
    )
    result = subprocess.run(
        [reference], input=lines, capture_output=True, text=True, check=True, encoding="utf-8"
    )
    expected = result.stdout.splitlines()
    assert len(expected) == len(all_cases)
    body = [
        "// Generated by tools/corpus/gen_regex_corpus.py from Rust's regex 1.13.1 (MIT OR Apache-2.0). Do not edit.",
        "// Each case: pattern, text, and every match's capture spans (see differential.jai).",
        "",
        "CASES :: Case.[",
    ]
    for (p, t), e in zip(all_cases, expected):
        body.append(
            "    .{ %s, %s, %s }," % (jai_string(p), jai_string(t), jai_string(e))
        )
    body.append("];")
    output = output_file()
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text("\n".join(body) + "\n", encoding="utf-8")
    print(f"wrote {len(all_cases)} cases to {output}")


if __name__ == "__main__":
    main()
