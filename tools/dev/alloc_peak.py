#!/usr/bin/env python3
"""Group the heap at the peak of a `jaic -dev_alloc_stats` run by who allocated it.

Build jaic on Linux with
`RUSTFLAGS=-Cforce-frame-pointers=yes CARGO_PROFILE_RELEASE_DEBUG=line-tables-only`, run it with
`-dev_alloc_stats`, keep its stderr, and read that here. `llvm-symbolizer` must be on PATH.

    alloc_peak.py stderr.txt [--phase NAME] [--depth N] [--func] [--top N]
                             [--grep REGEX] [--stacks N] [--frames N]

Each row is the bytes the stacks of one source file (or, with `--func`, one function) held when the
phase peaked, and the share of the sampled total. A row ending `via crate` allocated through that
dependency. `--stacks N` prints the N largest full stacks; `--grep` keeps the stacks with a frame
matching the expression.
"""
import argparse
import collections
import re
import subprocess
import sys

SKIP_FILES = ("alloc_profile.rs", "memory_limit.rs", "jaic-cli/src/main.rs")


def symbolize(exe, base, addrs):
    """Map each runtime return address to its inline frames, innermost first, as (function, file)."""
    uniq = sorted(set(addrs))
    inp = "".join(f"{exe} 0x{a - base - 1:x}\n" for a in uniq)
    out = subprocess.run(
        ["llvm-symbolizer", "--inlining", "--demangle", "--relative-address"],
        input=inp, capture_output=True, text=True, check=False, encoding="utf-8",
    ).stdout
    frames = {}
    for addr, text in zip(uniq, out.split("\n\n")):
        lines = text.strip().split("\n")
        fr = []
        for i in range(0, len(lines) - 1, 2):
            name = re.sub(r"::h[0-9a-f]{16}$", "", lines[i])
            name = re.sub(r" \(\.llvm\.\d+\)", "", name)
            fr.append((name, re.sub(r":\d+:\d+$", "", lines[i + 1])))
        frames[addr] = fr or [("?", "?")]
    return frames


def where(path):
    """`crates/jaic/src/sema/expr.rs` for ours, `crate-1.2.3` for a dependency, None for std."""
    if "/rustlib/" in path or path == "?" or path.startswith("/rustc/"):
        return None
    m = re.search(r"/(crates/.*)$", path)
    if m:
        return m.group(1)
    m = re.search(r"/registry/src/[^/]+/([^/]+)/", path)
    return m.group(1) if m else path


def owner(flat, depth, func=False):
    ext = None
    for name, path in flat:
        w = where(path)
        if w is None or path.endswith(SKIP_FILES):
            continue
        if w.startswith("crates/"):
            parts = w.split("/")
            key = "/".join(parts[1:1 + depth + 1]) if depth else w
            if func:
                key += " " + re.sub(r"<[^<>]*>", "", name)[:60]
            return key if ext is None else f"{key}  via {ext}"
        ext = ext or w
    return ext or "?"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("file")
    ap.add_argument("--depth", type=int, default=3, help="path segments under crates/ of the owning file to group by (0: whole path)")
    ap.add_argument("--top", type=int, default=40)
    ap.add_argument("--grep", help="only stacks with a frame whose function or file matches this regex")
    ap.add_argument("--phase", help="the phase whose peak to show (default: the highest)")
    ap.add_argument("--func", action="store_true", help="group by owning function too")
    ap.add_argument("--frames", type=int, default=12)
    ap.add_argument("--stacks", type=int, default=0, help="also print the N largest full stacks")
    a = ap.parse_args()

    blocks = []
    for line in open(a.file, errors="replace", encoding="utf-8"):
        if line.startswith("jaic-peak:"):
            m = re.match(r"jaic-peak: (\d+) (.*) ([0-9a-f]+) (\S+)$", line.strip())
            blocks.append((["jaic-peak:", m[1], m[2], m[3], m[4]], []))
        elif line.startswith("jaic-peak-stack:") and blocks:
            p = line.split()
            blocks[-1][1].append((int(p[1]), [int(x, 16) for x in p[2:]]))
    if not blocks:
        sys.exit("no jaic-peak line: run with -dev_alloc_stats")
    if a.phase:
        blocks = [b for b in blocks if b[0][2] == a.phase]
    header, rows = max(blocks, key=lambda b: int(b[0][1]))
    live, phase, base, exe = int(header[1]), header[2], int(header[3], 16), header[4]
    frames = symbolize(exe, base, [ip for _, st in rows for ip in st])
    total = sum(b for b, _ in rows)
    print(f"peak: {live/1e6:.1f} MB live in phase {phase}; sampled estimate {total/1e6:.1f} MB over {len(rows)} stacks")

    groups = collections.Counter()
    full = []
    for b, st in rows:
        flat = [f for ip in st for f in frames[ip]]
        groups[owner(flat, a.depth, a.func)] += b
        full.append((b, flat))

    for name, b in groups.most_common(a.top):
        print(f"{b/1e6:8.1f} MB {100*b/total:5.1f}%  {name}")

    full.sort(key=lambda x: -x[0])
    if a.grep:
        rx = re.compile(a.grep)
        full = [(b, f) for b, f in full if any(rx.search(n) or rx.search(p) for n, p in f)]
        print(f"{sum(b for b, _ in full)/1e6:.1f} MB match {a.grep}")
    for b, flat in full[: a.stacks]:
        print(f"\n{b/1e6:.1f} MB")
        shown = [f"{n}  ({where(p)})" for n, p in flat if where(p) and not p.endswith(SKIP_FILES)][: a.frames]
        for f in shown:
            print("   ", f[:170])


main()
