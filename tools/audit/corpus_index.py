#!/usr/bin/env python3
"""Indexes the public Jai corpus for the compiler surface audit.

Reads every `.jai` file of the reference repositories (never compiles them), blanks comments
and string literals, and records for each token the number of files that use it and a few
places. Repositories by people who opened issues on the project, repositories that vendor
other compilers' modules and the `excluded` folder are skipped. Writes one JSON file.

    JACKET_SOURCES=<sources folder> python3 -I tools/audit/corpus_index.py OUT.json [REPO_ROOT]
"""

import json
import os
import re
import sys
from multiprocessing import Pool

HOST = os.environ.get("JACKET_SOURCES")
if not HOST:
    sys.exit(
        "JACKET_SOURCES must name the sources folder (it holds repos/, claims/ and inventory/)"
    )
ROOT = sys.argv[2] if len(sys.argv) > 2 else os.path.join(HOST, "repos", "github")
# Owners of issues on the project (gh api repos/<repo>/issues?state=all) other than the maintainer.
EXCLUDED_OWNERS = {
    o.lower()
    for o in """AregevDev ElectronPie Hkmori15 KremSeb Parranoh PowerUser64
Sorrow-Scarlet ctzcs fenginsc jthinkthereforejam karriszou leiserfg max3a3 puchura spytheman
xingxingtie zhylmzr""".split()
}

SKIP = re.compile(r'//[^\n]*|"(?:\\.|[^"\\\n])*"|/\*|#string\s+([A-Za-z_]\w*)')
TOK = re.compile(
    r"#[A-Za-z_]\w*|@[A-Za-z_]\w*|[A-Za-z_]\w*|<<<=|>>>=|---|&&=|\|\|=|<<=|>>=|<<<|>>>|::|:=|->|=>|\.\.|\.\{|\.\[|\.\*"
    r"|<<|>>|<=|>=|==|!=|&&|\|\||\+=|-=|\*=|/=|%=|&=|\|=|\^=|\$\$|[-+*/%&|^~!<>=.,;:(){}\[\]?`$]"
)

# Spellings of forms, counted per file: name -> regex over blanked text.
FORMS = {
    "labelled-break-continue": r"\b(?:break|continue)\s+[A-Za-z_]\w*\s*;",
    "for-reverse": r"\bfor\s*<",
    "for-pointer": r"\bfor\s*\*",
    "for-named-it": r"\bfor\s+[A-Za-z_]\w*\s*(?:,\s*[A-Za-z_]\w*\s*)?:",
    "for-range": r"\bfor\s+[^;{]*\.\.",
    "remove-statement": r"\bremove\s+[A-Za-z_]\w*\s*;",
    "context-argument": r",,\s*[A-Za-z_]\w*\s*=",
    "spread-argument": r"[(,]\s*\.\.\s*[A-Za-z_]",
    "polymorphic-type-parameter": r"\$\s*[A-Za-z_]\w*",
    "baked-parameter": r"\$\$\s*[A-Za-z_]\w*",
    "restricted-polymorph": r"\$\s*[A-Za-z_]\w*\s*/\s*[A-Za-z_]",
    "struct-literal": r"\.\{",
    "array-literal": r"\.\[",
    "typed-struct-literal": r"[A-Za-z_\]]\s*\.\{",
    "typed-array-literal": r"[A-Za-z_\]]\s*\.\[",
    "uninitialised": r"=\s*---",
    "lambda": r"=>",
    "operator-overload": r"\boperator\s*(?:[-+*/%<>=!&|^~\[\]]+|\w+)\s*::",
    "operator-overload-index": r"\boperator\s*\[\]",
    "operator-overload-index-ref": r"\boperator\s*\*\[\]",
    "operator-overload-for-expansion": r"\bfor_expansion\s*::",
    "using-statement": r"\busing\s+[A-Za-z_]",
    "using-filter": r"\busing\s*,\s*(?:only|except|map)",
    "defer-statement": r"\bdefer\b",
    "ifx-expression": r"\bifx\b",
    "if-then": r"\bif\b[^;{]*\bthen\b",
    "case-in-if": r"\bcase\b",
    "cast-flag": r"\b(?:cast|xx)\s*,\s*(?:no_check|trunc|truncate|force)",
    "xx-autocast": r"\bxx\b",
    "cast": r"\bcast\s*(?:,\s*\w+\s*)*\(",
    "dot-cast": r"\.\(\s*[A-Za-z_*\[]",
    "inferred-member": r"(?<![\w\)\]])\.[A-Za-z_]\w*",
    "multiple-return": r"\)\s*->\s*[A-Za-z_*\[][^{;]*,[^{;]*\{",
    "multiple-assign": r"^\s*[A-Za-z_]\w*\s*,\s*[A-Za-z_]\w*\s*:?=",
    "named-argument": r"[(,]\s*[A-Za-z_]\w*\s*=\s*[^=]",
    "default-parameter": r"\(\s*[A-Za-z_]\w*\s*:\s*[A-Za-z_*\[][^=,)]*=",
    "anonymous-struct-in-struct": r"\bstruct\s*\{",
    "union": r"\bunion\s*\{",
    "enum-flags": r"\benum_flags\b",
    "enum-typed": r"\benum\s+[a-z_]\w*\s*\{",
    "struct-polymorphic": r"\bstruct\s*\(\s*\$",
    "type-directive-alias": r"#type\b",
    "proc-type-in-var": r":\s*\(\s*[^)]*\)\s*->",
    "push-context": r"\bpush_context\b",
    "scope-export-file": r"#scope_(?:file|export|module)",
    "here-string": r"#string\b",
    "note-with-args": r"@[A-Za-z_]\w*\s*\(",
    "heredoc-char": r"#char\b",
    "block-comment": r"/\*",
    "flag:#import,file": r"#import\s*,\s*file",
    "flag:#import,dir": r"#import\s*,\s*dir",
    "flag:#import,string": r"#import\s*,\s*string",
    "flag:#load,file": r"#load\s*,\s*(?:file|dir|string)",
    "flag:#insert,scope": r"#insert\s*,\s*scope",
    "flag:#insert,compile": r"#insert\s*,\s*compile",
    "flag:#run,stallable": r"#run\s*,\s*stallable",
    "flag:#type,distinct": r"#type\s*,\s*distinct",
    "flag:#type,isa": r"#type\s*,\s*isa",
    "flag:#code,null": r"#code\s*,\s*null",
    "flag:#library,link_always": r"#library\s*,\s*link_always",
    "flag:#library,no_dll": r"#library\s*,\s*no_dll",
    "flag:#library,system": r"#library\s*,\s*system",
    "flag:#no_abc-block": r"#no_(?:abc|aoc)\b",
    "flag:return,invoker": r"\breturn\s*,\s*invoker",
    "flag:defer,scope": r"\bdefer\s*,\s*scope",
    "flag:push_context,defer_pop": r"\bpush_context\s*,\s*defer_pop",
    "flag:inline-call": r"\binline\s+[A-Za-z_]\w*\s*\(",
    "flag:no_inline-call": r"\bno_inline\s+[A-Za-z_]\w*\s*\(",
    "flag:proc-body-directive": r"\)\s*(?:->[^{;=]*)?#(?:expand|c_call|no_context|foreign|compiler|intrinsic)",
    "for-conditional-direction": r"\bfor\s*[<*]\s*=",
    "for-custom-iterator": r"\bfor\s*:\s*[A-Za-z_]",
    "here-string-language": r"#string\s*,\s*[A-Za-z_]",
    "if-case-switch": r"\bif\s+[^;{\n]*==\s*\{",
    "dynamic-array-type": r"\[\s*\.\.\s*\]\s*[A-Za-z_*\[]",
    "slice-type": r"\[\s*\]\s*[A-Za-z_*\[]",
    "fixed-array-type": r"\[\s*(?:\d+|[A-Z_][A-Z_0-9]*)\s*\]\s*[A-Za-z_*\[]",
    "pointer-type": r":\s*\*\s*[A-Za-z_]",
    "lit:hex": r"(?<![\w.])0x[0-9a-fA-F_]+",
    "lit:binary": r"(?<![\w.])0b[01_]+",
    "lit:hexfloat": r"(?<![\w.])0[hH][0-9a-fA-F_]+",
    "lit:underscore-digits": r"(?<![\w.])\d+_\d+",
    "lit:float-exponent": r"\d\.\d+[eE][-+]?\d+",
    "lit:float-suffix-less": r"\d\.\d",
    "lit:negative-literal-cast": r"cast\s*\(\s*[su](?:8|16|32|64)\s*\)\s*-?\d",
    "member-using-struct": r"^\s*using\s+[A-Za-z_]\w*\s*:",
    "struct-member-align": r":\s*[^;=]*#align\b",
    "enum-member-explicit-value": r"^\s*[A-Z_a-z]\w*\s*::?\s*\d",
    "proc-overload-set": r"\b[A-Za-z_]\w*\s*::\s*\(\s*\)\s*#expand|\b[A-Za-z_]\w*\s*::\s*#procedure_of_call",
    "macro-expand": r"\)\s*(?:->[^{;=]*)?#expand\b",
    "insert-code-arg": r"#insert\s*,\s*scope\s*\(",
    "string-interpolation-hole": r"%\{",
    # forms jaic rejects
    "rejected:place-directive": r"#place\b",
    "rejected:loose-enum": r"\.loose\b",
    "rejected:foreign-library-directive": r"#foreign_(?:system_)?library\b",
    "rejected:ifx-then-semicolon": r"#ifx\b[^;{]*\bthen\b[^;{]*;\s*else",
    "rejected:address-of-struct-literal": r"(?<![\w\)\]])\*\s*[A-Za-z_]\w*\s*\.\{",
    "rejected:float-exponent-without-fraction": r"(?<![\w.])\d+[eE][-+]?\d+\b",
    "rejected:struct-align-directive": r"\bstruct\s*#align\b",
    "rejected:for-over-array-literal": r"\bfor\s+[^;{:]*:\s*\.\[",
    "rejected:target-features-directive": r"#target_features\b",
    "rejected:push-context-without-block": r"\bpush_context\s+[^{\n]*;",
    "rejected:main-returns-value": r"\bmain\s*::\s*\(\s*\)\s*->",
    "rejected:caller-location": r"#caller_location\b",
    "rejected:exists-on-expression": r"#exists\s*\(",
    "rejected:procedure-cast-to-integer": r"\bcast\s*\(\s*u64\s*\)\s*[A-Za-z_]\w*\s*;",
    "rejected:bare-procedure-type": r"^\s*[A-Za-z_]\w*\s*::\s*\([^()]*\)\s*->\s*[A-Za-z_*\[][^{;]*;",
    "rejected:note-with-spaces": r"@[A-Za-z_]\w*\([^)\n]*\s[^)\n]*\)",
    "rejected:backtick": r"`\s*(?:return|defer|push_context|[A-Za-z_]\w*)",
    "rejected:unnamed-library-directive": r"^\s*#library\b",
    "rejected:spread-with-other-varargs": r"\(\s*[A-Za-z_]\w*\s*,\s*\.\.\s*[A-Za-z_]",
}
FORM_RE = {k: re.compile(v, re.M) for k, v in FORMS.items()}


def blank(text):
    out = []
    pos = 0
    n = len(text)
    while True:
        m = SKIP.search(text, pos)
        if not m:
            out.append(text[pos:])
            break
        out.append(text[pos : m.start()])
        s = m.group(0)
        if s.startswith("/*"):
            depth, i = 1, m.end()
            while depth and i < n:
                a, b = text.find("/*", i), text.find("*/", i)
                if b < 0:
                    i = n
                    break
                if 0 <= a < b:
                    depth += 1
                    i = a + 2
                else:
                    depth -= 1
                    i = b + 2
            end = i
        elif s.startswith("#string"):
            term = m.group(1)
            e = re.compile(
                r"(?m)^[ \t]*" + re.escape(term) + r"\b|" + re.escape(term) + r"\b"
            )
            nl = text.find("\n", m.end())
            mm = e.search(text, nl if nl >= 0 else m.end())
            end = mm.end() if mm else n
            out.append("#string")
            out.append(re.sub(r"[^\n]", " ", text[m.start() + 7 : end]))
            pos = end
            continue
        else:
            end = m.end()
        out.append(re.sub(r"[^\n]", " ", text[m.start() : end]))
        pos = end
    return "".join(out)


def scan(path):
    try:
        raw = open(path, encoding="utf-8", errors="replace").read()
    except OSError:
        return path, {}, {}
    text = blank(raw)
    first = {}
    for m in TOK.finditer(text):
        t = m.group(0)
        if t not in first:
            first[t] = m.start()
    lines = {t: text.count("\n", 0, p) + 1 for t, p in first.items()}
    forms = {}
    for k, r in FORM_RE.items():
        m = r.search(text)
        if m:
            forms[k] = text.count("\n", 0, m.start()) + 1
    return path, lines, forms


def repos():
    skip = set()
    p = os.path.join(HOST, "audit", "vendored-repos.json")
    if os.path.exists(p):
        skip |= {k.split("/", 1)[-1].lower() for k in json.load(open(p))}
    for line in open(os.path.join(HOST, "inventory", "high-risk-review.tsv")):
        f = line.rstrip("\n").split("\t")
        if len(f) > 1 and f[1] == "excluded":
            skip.add(f[0].replace("/", "--").lower())
    keep, dropped = [], []
    for d in sorted(os.listdir(ROOT)):
        owner = d.split("--", 1)[0].lower()
        if owner in EXCLUDED_OWNERS or d.lower() in skip:
            dropped.append(d)
        else:
            keep.append(d)
    return keep, dropped


def main():
    keep, dropped = repos()
    files = []
    for d in keep:
        for dp, dn, fn in os.walk(os.path.join(ROOT, d)):
            dn[:] = [x for x in dn if x not in (".git", ".build", "node_modules")]
            files += [os.path.join(dp, f) for f in fn if f.endswith(".jai")]
    tokens, forms = {}, {}
    with Pool(4) as pool:
        for path, lines, fm in pool.imap_unordered(scan, files, chunksize=32):
            for t, ln in lines.items():
                e = tokens.setdefault(t, [0, []])
                e[0] += 1
                if len(e[1]) < 3:
                    e[1].append([path, ln])
            for k, ln in fm.items():
                e = forms.setdefault(k, [0, []])
                e[0] += 1
                if len(e[1]) < 3:
                    e[1].append([path, ln])
    json.dump(
        {
            "files": len(files),
            "repos": len(keep),
            "dropped_repos": dropped,
            "tokens": tokens,
            "forms": forms,
        },
        open(sys.argv[1], "w"),
    )
    print(len(files), "files", len(keep), "repos", len(dropped), "dropped")


if __name__ == "__main__":
    main()
