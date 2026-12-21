#!/usr/bin/env python3
"""Builds tools/audit/surface.tsv: the language surface jaic implements and the public
evidence for each item.

The items come from the parser and checker sources (`crates/jaic-syntax`, `crates/jaic/src`),
never from the docs. Evidence comes from three places:

- the corpus index written by `tools/audit/corpus_index.py` (public repositories),
- the claim files of the public videos and posts (`$JACKET_SOURCES/claims`),
- the stdlib citation manifests (`docs/sources/citations`), for names of the `Compiler` module.

    JACKET_SOURCES=<sources folder> python3 -I tools/audit/compiler_surface.py CORPUS.json tools/audit/surface.tsv

`surface.tsv` lists the language surface jaic implements, one row per item, with the public evidence for it. It is derived from the parser and checker sources, not from the docs.

## Columns

- `feature`: the item as written in a program (`#run`, `for < xs`, `Compiler.add_build_file`). A diagnostic code is shown in brackets.
- `kind`: `keyword`, `literal`, `implicit-name`, `builtin-type`, `builtin-procedure`, `builtin-constant`, `directive`, `directive-flag`, `statement-flag`, `expression-flag`, `cast-flag`, `using-filter`, `note`, `note-form`, `operator`, `operator-rule`, `punctuation`, `statement-form`, `expression-form`, `declaration-form`, `type-form`, `literal-form`, `lexical-form`, `intrinsic`, `compiler-api`, `build-option`, `build-option-value`, `implicit-lookup`, `directive-body`, `rejection` (a construct jaic refuses), `diagnostic-rule` and `diagnostic`.
- `impl`: the first place the parser or checker acts on it, as `file:line`.
- `evidence`: the sources that show the item in public use, joined with `+`: `corpus`, `claims`, `ocr`, `citation`. `none` means no source was found. A `rejection` row says whether public code uses the spelling jaic rejects. `n/a` marks a diagnostic that is not a language rule, and `see-feature` one whose rule is a feature row.
- `corpus_files`, `corpus_example`: the number of corpus files that use the item, and one `repository/path:line`.
- `claims`, `claim_example`: the number of claims that mention it, and the best one as `claim:<id> <folder>/<source>@<time>`.
- `ocr`, `ocr_example`: names read on screen in streams.
- `citations`, `citation_example`: stdlib citation manifests that cite the name (used for `Compiler` names).
- `note`: what is special about the row.

## Sources

- The corpus is every `.jai` file in the corpus repositories, with comments and strings blanked. Repositories by people who opened issues on the project, repositories that vendor copies of modules, and the `excluded` folder are left out.
- The claims are the claim files of public videos and posts. A claim counts when its code, subject or text names the item.
- A corpus or claim hit shows the item is used or discussed in public. It does not show the behaviour jaic gives it matches.

## Regenerating

```sh
JACKET_SOURCES=<sources folder> python3 -I tools/audit/corpus_index.py corpus.json
JACKET_SOURCES=<sources folder> python3 -I tools/audit/compiler_surface.py corpus.json tools/audit/surface.tsv
```
`corpus_index.py` only reads files; it never compiles them.

An item with `none` is documented as jaic's own design; the audit removes nothing from the compiler.
"""

import glob
import json
import os
import re
import sys
from collections import defaultdict

from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from sources.exclusions import load_owners  # noqa: E402

REPO = os.getcwd()
SOURCES = os.environ.get("JACKET_SOURCES")
if not SOURCES:
    sys.exit(
        "JACKET_SOURCES must name the sources folder (it holds repos/, claims/ and inventory/)"
    )
CLAIMS = os.path.join(SOURCES, "claims")
CORPUS = json.load(open(sys.argv[1], encoding="utf-8"))
OUT = sys.argv[2]
# Owners of issues and pull requests on the project (docs/sources/excluded-owners.tsv, tools/sources/exclusions.py).
EXCLUDED_OWNERS = set(load_owners())


def read(path):
    return open(os.path.join(REPO, path), encoding="utf-8").read()


# ---------------------------------------------------------------- implementing places

SKIP_PATH = re.compile(
    r"test|lexicon\.rs|catalog\.rs|highlight\.rs|/render|/docs|/ide/|/ide\.rs|ide_facts|asm_ide|doc_comments|suggest\.rs|/convert/|/lsp"
)
GROUPS = [
    (
        "crates/jaic-syntax/src/parser",
        "crates/jaic-syntax/src/lexer",
        "crates/jaic-syntax/src/ast",
    ),
    ("crates/jaic/src/sema",),
    (
        "crates/jaic/src/build",
        "crates/jaic/src/lang_items.rs",
        "crates/jaic/src/builtin_keys.rs",
        "crates/jaic/src/record_build.rs",
        "crates/jaic/src/records.rs",
    ),
    ("crates/jaic-syntax/src", "crates/jaic/src"),
]
_files = {}


def lines_of(path):
    if path not in _files:
        _files[path] = (
            open(os.path.join(REPO, path), encoding="utf-8", errors="replace")
            .read()
            .split("\n")
        )
    return _files[path]


def rs_files(prefix):
    p = os.path.join(REPO, prefix)
    if os.path.isfile(p):
        return [prefix]
    out = []
    for dp, dn, fn in os.walk(p):
        for f in sorted(fn):
            if f.endswith(".rs"):
                out.append(os.path.relpath(os.path.join(dp, f), REPO))
    order = [
        "stmt.rs",
        "expr.rs",
        "decl.rs",
        "aggregate.rs",
        "procedure.rs",
        "mod.rs",
        "directive_stmt.rs",
        "directive.rs",
    ]
    return sorted(
        out,
        key=lambda f: (
            order.index(os.path.basename(f)) if os.path.basename(f) in order else 99,
            f,
        ),
    )


def find_impl(pattern, groups=None):
    """First `file:line` that matches `pattern` (a regex) outside comments, tests and tools."""
    rx = re.compile(pattern)
    for group in groups or GROUPS:
        for prefix in group:
            for path in rs_files(prefix):
                if SKIP_PATH.search(path):
                    continue
                for i, line in enumerate(lines_of(path), 1):
                    s = line.lstrip()
                    if s.startswith("//"):
                        continue
                    if rx.search(line):
                        return f"{path}:{i}"
    return ""


def q(name):
    return r'"' + re.escape(name) + r'"'


# ---------------------------------------------------------------- claims

DIR_ORDER = [
    "jblow-streams",
    "jblow-talks",
    "stream-archives",
    "interviews",
    "community-videos",
    "collected-youtube",
    "other",
    "written",
]
KIND_ORDER = [
    "directive",
    "syntax",
    "compiler_behavior",
    "semantics",
    "example_code",
    "module_api",
    "ocr_on_screen",
]
TOK = re.compile(r"#[A-Za-z_]\w*|@[A-Za-z_]\w*|[A-Za-z_]\w*")

claim_tokens = defaultdict(list)  # token -> [(rank, id, locator, kind)]
claim_text = []  # (rank, id, locator, kind, code)
ocr_tokens = defaultdict(list)


def load_claims():
    n = 0
    for di, d in enumerate(DIR_ORDER):
        for f in sorted(glob.glob(f"{CLAIMS}/{d}/*.jsonl")):
            for line in open(f, encoding="utf-8", errors="replace"):
                try:
                    c = json.loads(line)
                except ValueError:
                    continue
                cite = c.get("cite") or {}
                sid = str(cite.get("source_id", ""))
                if (
                    d == "written"
                    and "/" in sid
                    and sid.split("/", 1)[0].lower() in EXCLUDED_OWNERS
                ):
                    continue
                n += 1
                kind = c.get("kind", "")
                loc = f"{sid}@{cite.get('start') or cite.get('date') or ''}".rstrip("@")
                ref = f"claim:{c.get('id')} {d}/{loc}"
                ki = KIND_ORDER.index(kind) if kind in KIND_ORDER else len(KIND_ORDER)
                code = c.get("code") or ""
                subj = c.get("subject") or ""
                strong = f"{code} {subj} {c.get('claim') or ''}"
                if kind == "ocr_on_screen":
                    for t in set(TOK.findall(subj)):
                        ocr_tokens[t].append((di, ref))
                    continue
                seen = set()
                for t in TOK.findall(strong):
                    if t in seen:
                        continue
                    seen.add(t)
                    in_code = (
                        bool(re.search(r"(?<![\w#@])" + re.escape(t) + r"\b", code))
                        or t == subj
                        or t == "#" + subj
                    )
                    claim_tokens[t].append((0 if in_code else 1, ki, di, ref))
                claim_text.append(
                    (ki, di, ref, code + " " + subj + " " + (c.get("claim") or ""))
                )
    return n


def claim_hit(tok):
    hits = claim_tokens.get(tok, [])
    if not hits:
        return 0, ""
    best = min(hits)
    return len(hits), best[3]


def claim_regex(rx):
    r = re.compile(rx)
    n, best = 0, None
    for ki, di, ref, text in claim_text:
        if r.search(text):
            n += 1
            if best is None or (ki, di) < best[0]:
                best = ((ki, di), ref)
    return n, (best[1] if best else "")


# ---------------------------------------------------------------- stdlib citation manifests

cite_by_name = defaultdict(list)


def load_cites():
    for f in sorted(glob.glob(os.path.join(REPO, "docs/sources/citations/*.jsonl"))):
        base = os.path.basename(f)[:-6]
        for line in open(f, encoding="utf-8"):
            try:
                c = json.loads(line)
            except ValueError:
                continue
            decl = c["declaration"]
            cite_by_name[decl.split(".")[-1]].append(
                (c.get("tier", ""), base, decl, c["key"], c["locator"])
            )


def cite_hit(name, module=None):
    hits = [
        h
        for h in cite_by_name.get(name, [])
        if module is None or h[2].startswith(module + ".")
    ]
    if not hits:
        return 0, ""
    order = {"spoken": 0, "screen": 1, "public": 2, "code": 3}
    hits.sort(key=lambda h: order.get(h[0], 4))
    h = hits[0]
    return len(hits), f"cite:{h[1]} {h[2]} [{h[3]}, {h[4]}]"


# ---------------------------------------------------------------- corpus


def corpus_hit(tok=None, form=None):
    e = CORPUS["tokens"].get(tok) if tok else CORPUS["forms"].get(form)
    if not e:
        return 0, ""
    path, line = e[1][0]
    return e[
        0
    ], f"{os.path.relpath(path, os.path.join(SOURCES, 'repos', 'github'))}:{line}"


# ---------------------------------------------------------------- rows

rows = []


def add(
    feature,
    kind,
    impl,
    tok=None,
    form=None,
    claim_tok="",
    claim_rx=None,
    cite=None,
    note="",
    ocr_tok=None,
    corpus_na=False,
):
    c_n, c_ex = (0, "") if corpus_na else corpus_hit(tok, form)
    if claim_rx:
        k_n, k_ex = claim_regex(claim_rx)
    else:
        k_n, k_ex = claim_hit(claim_tok or tok or "")
    o_n, o_ex = 0, ""
    ot = ocr_tok or (tok or "")
    if ot in ocr_tokens:
        o_n = len(ocr_tokens[ot])
        o_ex = "ocr:" + min(ocr_tokens[ot])[1]
    s_n, s_ex = cite if cite else (0, "")
    ev = []
    if c_n:
        ev.append("corpus")
    if k_n:
        ev.append("claims")
    if o_n:
        ev.append("ocr")
    if s_n:
        ev.append("citation")
    rows.append(
        dict(
            feature=feature,
            kind=kind,
            impl=impl,
            evidence="+".join(ev) or "none",
            corpus_files=c_n,
            corpus_example=c_ex,
            claims=k_n,
            claim_example=k_ex,
            ocr=o_n,
            ocr_example=o_ex,
            citations=s_n,
            citation_example=s_ex,
            note=note,
        )
    )


# ---------------------------------------------------------------- sources of the lists


def lexicon_lists():
    lex = read("crates/jaic-syntax/src/lexicon.rs")
    words = re.findall(
        r'Word \{\s*name: "([^"]+)",\s*class: WordClass::(\w+),\s*reserved: (true|false)',
        lex,
    )
    i = lex.index("pub const TYPES")
    types = re.findall(r'"([^"]+)"', lex[i : lex.index("];", i)])
    i = lex.index("pub const DIRECTIVES")
    dirs = re.findall(
        r'name: "([a-z_]+)"', lex[i : lex.index("pub fn directive_about")]
    )
    return words, types, dirs


def enum_by_name(path, start):
    t = read(path)
    i = t.index(start)
    j = t.index("}", i)
    return re.findall(r'(\w+) = "([^"]+)"', t[i:j])


def pascal(s):
    return "".join(p.capitalize() for p in s.split("_"))


def main():
    n_claims = load_claims()
    load_cites()
    words, types, lex_dirs = lexicon_lists()

    # --- keywords, literals, implicit variables, builtin procedures
    cls_kind = {
        "Conditional": "keyword",
        "Repeat": "keyword",
        "Statement": "keyword",
        "Declaration": "keyword",
        "Operator": "keyword",
        "Boolean": "literal",
        "Constant": "literal",
        "Variable": "implicit-name",
        "Intrinsic": "builtin-procedure",
    }
    seen_words = set()
    for name, cls, _ in words:
        seen_words.add(name)
        if cls == "Intrinsic":
            impl = find_impl(r'\("' + name + r'", BuiltinProc::')
        elif name in ("it", "it_index"):
            impl = find_impl(q(name))
        elif name == "context":
            impl = find_impl(r'"context" =>', GROUPS[:1])
        elif name in ("true", "false", "null"):
            impl = find_impl(q(name), GROUPS[:1]) or find_impl(
                r"ExprKind::(Bool|Null)", GROUPS[:1]
            )
        else:
            impl = (
                find_impl(r'"' + name + r'" => (?:Keyword|StmtKind)::', GROUPS[:1])
                or find_impl(
                    r'(?:at_kw|eat_kw|kw_at|expect_kw)\([^)]*"' + name + r'"',
                    GROUPS[:1],
                )
                or find_impl(q(name), GROUPS[:1])
            )
        add(name, cls_kind[cls], impl, tok=name)
    add(
        "is_value_type",
        "builtin-procedure",
        find_impl(r'\("is_value_type", BuiltinProc::'),
        tok="is_value_type",
        note="not in the lexicon table",
    )

    # --- types
    sema_types = re.findall(
        r'\("([A-Za-z_0-9]+)", (?:TypeId::[A-Z0-9]+|register)\)',
        read("crates/jaic/src/sema/scope/builtins.rs"),
    )
    for t in dict.fromkeys(types + sema_types):
        add(
            t,
            "builtin-type",
            find_impl(r'\("' + re.escape(t) + r'", (?:TypeId::|register)'),
            tok=t,
        )
    add("long_double", "builtin-type", find_impl(q("long_double")), tok="long_double")

    # --- constants the compiler defines in the root scope
    for name in re.findall(
        r'^\s+"([A-Z_]+)",$', read("crates/jaic/src/sema/scope/builtins.rs"), re.M
    ):
        add(
            name,
            "builtin-constant",
            find_impl(r'"' + name + r'" =>', [("crates/jaic/src/sema/decls.rs",)]),
            tok=name,
        )

    # --- directives: the lexicon table plus every name the parser reads
    expr_dirs = [
        n
        for _, n in enum_by_name(
            "crates/jaic-syntax/src/parser/directive.rs",
            "pub(super) enum Directive by name",
        )
    ]
    proc_flags = [
        n
        for _, n in enum_by_name(
            "crates/jaic-syntax/src/parser/procedure.rs",
            "pub(super) enum ProcFlag by name",
        )
    ]
    stmt_src = read("crates/jaic-syntax/src/parser/directive_stmt.rs")
    stmt_dirs = re.findall(r'^\s+"([a-z_]+)"(?: \| "[a-z_]+")* =>', stmt_src, re.M)
    stmt_dirs += [
        "foreign_library",
        "foreign_system_library",
        "library",
        "system_library",
        "import",
        "load",
    ]
    parsed = set(expr_dirs + proc_flags + stmt_dirs)
    for name in sorted(set(lex_dirs) | parsed):
        impl = find_impl(q(name), GROUPS[:1]) or find_impl(q(name))
        notes = []
        if name not in lex_dirs:
            notes.append("read by the parser, not in the lexicon table")
        if name not in parsed:
            notes.append("lexicon table only; no parser handling by name")
        add("#" + name, "directive", impl, tok="#" + name, note="; ".join(notes))

    # --- directive and statement flags (corpus is searched by the flag's own spelling)
    flag_rows = [
        ("#import,file", "directive-flag", q("file"), "flag:#import,file"),
        ("#import,dir", "directive-flag", q("dir"), "flag:#import,dir"),
        ("#import,string", "directive-flag", q("string"), "flag:#import,string"),
        (
            "#load,file|dir|string",
            "directive-flag",
            r'"file" \| "dir" \| "string"',
            "flag:#load,file",
        ),
        ("#insert,scope(expr)", "directive-flag", r'"scope"', "flag:#insert,scope"),
        ("#run,stallable", "directive-flag", r'"stallable"', "flag:#run,stallable"),
        ("#type,distinct", "directive-flag", r'"distinct" =>', "flag:#type,distinct"),
        ("#type,isa", "directive-flag", r'"isa" =>', "flag:#type,isa"),
        ("#code,null", "directive-flag", r'as_str\(\) == "null"', "flag:#code,null"),
        (
            "#no_abc / #no_aoc before a block, loop or if",
            "directive-flag",
            r"fn check_bits",
            "flag:#no_abc-block",
        ),
        (
            "#library,link_always",
            "directive-flag",
            q("link_always"),
            "flag:#library,link_always",
        ),
        ("#library,no_dll", "directive-flag", q("no_dll"), "flag:#library,no_dll"),
        ("#library,system", "directive-flag", q("system"), "flag:#library,system"),
        (
            "return,invoker",
            "statement-flag",
            r'at_attached_flag\("invoker"\)',
            "flag:return,invoker",
        ),
        (
            "defer,scope(expr)",
            "statement-flag",
            r'at_attached_flag\("scope"\)',
            "flag:defer,scope",
        ),
        (
            "push_context,defer_pop",
            "statement-flag",
            r'"defer_pop"',
            "flag:push_context,defer_pop",
        ),
        (
            "inline call `inline f(x)`",
            "expression-flag",
            r'"inline"',
            "flag:inline-call",
        ),
        (
            "no_inline call `no_inline f(x)`",
            "expression-flag",
            r'"no_inline"',
            "flag:no_inline-call",
        ),
        (
            "procedure header directives after `)`",
            "declaration-form",
            r"enum ProcFlag",
            "flag:proc-body-directive",
        ),
    ]
    for feat, kind, rx, form in flag_rows:
        first = re.split(r"[|( ]", feat)[0]
        crx = re.sub(r"\\,", r"\\s*,\\s*", re.escape(first)) if "," in first else None
        add(feat, kind, find_impl(rx), form=form, claim_rx=crx)

    # --- cast flags, using filters
    lex = read("crates/jaic-syntax/src/lexicon.rs")
    for name in re.findall(
        r'^\s+\(\s*"([a-z_]+)",$',
        lex[lex.index("pub const CAST_FLAGS") : lex.index("pub fn is_cast_flag")],
        re.M,
    ):
        add(
            f"cast,{name}",
            "cast-flag",
            find_impl(q(name), GROUPS[:1]) or find_impl(r"cast_flag|CastFlags"),
            form="cast-flag",
            claim_rx=r"(?:cast|xx),\s*" + name,
        )
    for name in ("only", "except", "map"):
        add(
            f"using,{name}",
            "using-filter",
            find_impl(
                q(name) if name != "map" else r"UsingFilterKind::Map", GROUPS[:1]
            ),
            form="using-filter",
            claim_rx=r"using\s*,\s*" + name,
        )

    # --- notes
    mod = read("crates/jaic/src/sema/mod.rs")
    for const, name in re.findall(r'const (\w+_NOTE): &str = "([^"]+)"', mod):
        add(
            "@" + name,
            "note",
            find_impl(
                r"\b" + const + r"\b",
                [
                    (
                        "crates/jaic/src/sema/procs",
                        "crates/jaic/src/sema/decls.rs",
                        "crates/jaic/src/sema/modules",
                        "crates/jaic/src/sema/driver.rs",
                    )
                ],
            ),
            tok="@" + name,
            note="read by the compiler",
        )
    add(
        "@PrintLike",
        "note",
        "crates/jaic/src/format_string.rs:10",
        tok="@PrintLike",
        note="compile-time format argument count check",
    )
    add(
        "@Interpolates",
        "note",
        "crates/jaic/src/interpolate.rs:42",
        tok="@Interpolates",
        note="string interpolation holes",
    )
    add(
        '@note notes in general (`@name`, `@"text"`)',
        "note",
        find_impl(r"Tok::Note"),
        form="note-with-args",
        claim_tok="notes",
        tok=None,
    )

    # --- operators and punctuation
    punct = read("crates/jaic-syntax/src/lexer/punct.rs")
    texts = re.findall(r"/// `([^`]+)`", punct)
    desc = {
        "::": "constant declaration",
        ":=": "inferred declaration",
        "->": "return type",
        "=>": "lambda",
        "..": "range / spread",
        ".{": "struct literal",
        ".[": "array literal",
        ".*": "dereference suffix",
        "---": "uninitialised",
        "<<": "dereference / shift left",
        ">>": "shift right",
        "<<<": "rotate left",
        ">>>": "rotate right",
        "$": "polymorphic variable",
        "$$": "baked parameter",
        "`": "macro backtick",
        "?": "unknown",
        "~": "bitwise not",
        "^": "bit xor / pointer",
    }
    for t in texts:
        if t == "`":
            add(
                "`",
                "punctuation",
                find_impl(r"P::Backtick"),
                tok="`",
                note="backtick forms: see deprecated-backtick",
            )
            continue
        impl = find_impl(
            r"P::"
            + {
                "<<<=": "RotlAssign",
                ">>>=": "RotrAssign",
                "---": "Uninit",
                "&&=": "AndAndAssign",
                "||=": "OrOrAssign",
                "<<=": "ShlAssign",
                ">>=": "ShrAssign",
                "<<<": "Rotl",
                ">>>": "Rotr",
                "::": "ColonColon",
                ":=": "ColonEq",
                "->": "Arrow",
                "=>": "FatArrow",
                "..": "DotDot",
                ".{": "DotBrace",
                ".[": "DotBracket",
                ".*": "DotStar",
                "<<": "Shl",
                ">>": "Shr",
                "<=": "Le",
                ">=": "Ge",
                "==": "EqEq",
                "!=": "Ne",
                "&&": "AndAnd",
                "||": "OrOr",
                "+=": "AddAssign",
                "-=": "SubAssign",
                "*=": "MulAssign",
                "/=": "DivAssign",
                "%=": "RemAssign",
                "&=": "AndAssign",
                "|=": "OrAssign",
                "^=": "XorAssign",
                "$$": "DollarDollar",
                "{": "LBrace",
                "}": "RBrace",
                "[": "LBracket",
                "]": "RBracket",
                "(": "LParen",
                ")": "RParen",
                ";": "Semi",
                ",": "Comma",
                ":": "Colon",
                ".": "Dot",
                "$": "Dollar",
                "+": "Plus",
                "-": "Minus",
                "*": "Star",
                "/": "Slash",
                "%": "Percent",
                "=": "Eq",
                "!": "Bang",
                "<": "Lt",
                ">": "Gt",
                "|": "Pipe",
                "&": "Amp",
                "^": "Caret",
                "~": "Tilde",
                "?": "Question",
            }.get(t, "None")
            + r"\b",
            GROUPS[:1],
        )
        add(
            t,
            "operator"
            if re.fullmatch(r"[-+*/%&|^~!<>=]+|<<<|>>>|&&|\|\|", t)
            else "punctuation",
            impl,
            tok=t,
            note=desc.get(t, ""),
            claim_tok=t if len(t) > 1 else "",
        )
    add(
        "binary operator precedence (`||` < `&&` < `==` < `<` < `+ -` < `%` < `* /` < bitwise)",
        "operator-rule",
        find_impl(r"P::OrOr => \(1, BinOp::Or\)"),
        form=None,
        tok=None,
        claim_rx=r"(?i)operator precedence|precedence of",
    )
    add(
        "unary `-` `+` `!` `~` `*` `<<` `.*`",
        "operator",
        find_impl(r"UnOp::"),
        tok=None,
        form=None,
        claim_rx=r"(?i)\bunary\b",
    )
    add(
        "compound assignment (`+=` `-=` ... `<<<=`)",
        "operator",
        find_impl(r"fn assign_op"),
        tok="+=",
    )

    # --- statement and expression forms
    P_ = "crates/jaic-syntax/src/parser/"
    forms = [
        (
            "labelled break/continue",
            "statement-form",
            (P_ + "stmt.rs", r"fn parse_jump"),
            "labelled-break-continue",
            None,
        ),
        (
            "for loop over range `a..b`",
            "statement-form",
            (P_ + "stmt.rs", r"ForOver::Range"),
            "for-range",
            None,
        ),
        (
            "for loop with named iterator and index `for x, i: xs`",
            "statement-form",
            (P_ + "stmt.rs", r"fn parse_for\b"),
            "for-named-it",
            None,
        ),
        (
            "for < xs (reverse iteration)",
            "statement-form",
            (P_ + "stmt.rs", r"reverse = true"),
            "for-reverse",
            r"for\s*<",
        ),
        (
            "for * xs (iterate by pointer)",
            "statement-form",
            (P_ + "stmt.rs", r"by_pointer = true"),
            "for-pointer",
            r"for\s*\*",
        ),
        (
            "for <=cond / *=cond (direction chosen by a condition)",
            "statement-form",
            (P_ + "stmt.rs", r"reverse_if = Some"),
            "for-conditional-direction",
            r"for\s*[<*]\s*=",
        ),
        (
            "for: path xs (custom iterator modifier)",
            "statement-form",
            (P_ + "stmt.rs", r"iterator"),
            "for-custom-iterator",
            None,
        ),
        (
            "remove in a for loop",
            "statement-form",
            (P_ + "stmt.rs", r"Keyword::Remove"),
            "remove-statement",
            None,
        ),
        (
            "if x == { case ... } (switch)",
            "statement-form",
            (P_ + "stmt.rs", r"StmtKind::Switch"),
            "if-case-switch",
            None,
        ),
        (
            "#if x == { case ... } (static switch)",
            "statement-form",
            (P_ + "directive_stmt.rs", r"StaticSwitch"),
            None,
            None,
        ),
        (
            "while loop",
            "statement-form",
            (P_ + "stmt.rs", r"StmtKind::While"),
            None,
            None,
        ),
        (
            "defer statement",
            "statement-form",
            (P_ + "stmt.rs", r"StmtKind::Defer"),
            "defer-statement",
            None,
        ),
        (
            "using statement and using members",
            "statement-form",
            (P_ + "stmt.rs", r"StmtKind::Using"),
            "using-statement",
            None,
        ),
        (
            "using on struct members `using v: Vector3;`",
            "declaration-form",
            (P_ + "aggregate.rs", r"using"),
            "member-using-struct",
            None,
        ),
        (
            "push_context block",
            "statement-form",
            (P_ + "stmt.rs", r"StmtKind::PushContext"),
            "push-context",
            None,
        ),
        (
            "multiple assignment `a, b = b, a`",
            "statement-form",
            (P_ + "stmt.rs", r"Assign"),
            "multiple-assign",
            None,
        ),
        (
            "ifx expression",
            "expression-form",
            (P_ + "expr.rs", r"ExprKind::Ifx"),
            "ifx-expression",
            None,
        ),
        (
            "if cond then stmt",
            "statement-form",
            (P_ + "stmt.rs", r'"then"'),
            "if-then",
            None,
        ),
        (
            "struct literal `T.{..}`",
            "expression-form",
            (P_ + "expr.rs", r"ExprKind::StructLit"),
            "typed-struct-literal",
            None,
        ),
        (
            "inferred struct literal `.{..}`",
            "expression-form",
            (P_ + "expr.rs", r"DotBrace"),
            "struct-literal",
            None,
        ),
        (
            "array literal `T.[..]`",
            "expression-form",
            (P_ + "expr.rs", r"ExprKind::ArrayLit"),
            "typed-array-literal",
            None,
        ),
        (
            "inferred member `.name`",
            "expression-form",
            (P_ + "expr.rs", r"InferredMember"),
            "inferred-member",
            None,
        ),
        (
            "lambda `x => expr`",
            "expression-form",
            (P_ + "procedure.rs", r"FatArrow|Lambda"),
            "lambda",
            None,
        ),
        (
            "named call arguments",
            "expression-form",
            (P_ + "expr.rs", r"name: Some|P::Eq"),
            "named-argument",
            None,
        ),
        (
            "default parameter values",
            "declaration-form",
            (P_ + "procedure.rs", r"default"),
            "default-parameter",
            None,
        ),
        (
            "context argument `f(x,, allocator = a)`",
            "expression-form",
            (P_ + "expr.rs", r"context"),
            "context-argument",
            None,
        ),
        (
            "spread argument `f(..xs)`",
            "expression-form",
            (P_ + "expr.rs", r"spread"),
            "spread-argument",
            None,
        ),
        (
            "multiple return values",
            "declaration-form",
            (P_ + "procedure.rs", r"fn parse_returns"),
            "multiple-return",
            None,
        ),
        (
            "polymorphic parameter `$T`",
            "declaration-form",
            (P_ + "expr.rs", r"PolyVar"),
            "polymorphic-type-parameter",
            None,
        ),
        (
            "baked parameter `$$x`",
            "declaration-form",
            (P_ + "expr.rs", r"baked"),
            "baked-parameter",
            None,
        ),
        (
            "restricted polymorph `$T/Interface`",
            "declaration-form",
            (P_ + "expr.rs", r"PolyRestricted"),
            "restricted-polymorph",
            None,
        ),
        (
            "polymorphic struct `struct($T)`",
            "declaration-form",
            (P_ + "aggregate.rs", r"params"),
            "struct-polymorphic",
            None,
        ),
        (
            "operator overload `operator +`",
            "declaration-form",
            (P_ + "decl.rs", r"operator"),
            "operator-overload",
            None,
        ),
        (
            "operator [] overload",
            "declaration-form",
            (P_ + "decl.rs", r"operator"),
            "operator-overload-index",
            None,
        ),
        (
            "operator *[] overload",
            "declaration-form",
            (P_ + "decl.rs", r"operator"),
            "operator-overload-index-ref",
            None,
        ),
        (
            "for_expansion overload",
            "declaration-form",
            ("crates/jaic/src/sema/stmt/loops.rs", r"for_expansion"),
            "operator-overload-for-expansion",
            None,
        ),
        (
            "uninitialised `x: T = ---`",
            "expression-form",
            (P_ + "expr.rs", r"ExprKind::Uninit"),
            "uninitialised",
            None,
        ),
        (
            "dot cast `x.(T)`",
            "expression-form",
            (P_ + "expr.rs", r"`value\.\(T\)`"),
            "dot-cast",
            None,
        ),
        (
            "cast(T) x",
            "expression-form",
            (P_ + "expr.rs", r"ExprKind::Cast"),
            "cast",
            None,
        ),
        (
            "xx auto-cast",
            "expression-form",
            (P_ + "expr.rs", r'"xx"'),
            "xx-autocast",
            None,
        ),
        (
            "anonymous struct type",
            "declaration-form",
            (P_ + "aggregate.rs", r"StructKind::Struct"),
            "anonymous-struct-in-struct",
            None,
        ),
        ("union", "declaration-form", (P_ + "aggregate.rs", r"union"), "union", None),
        (
            "enum with a backing type `enum u8 { }`",
            "declaration-form",
            (P_ + "aggregate.rs", r"EnumLit"),
            "enum-typed",
            None,
        ),
        (
            "enum_flags",
            "declaration-form",
            (P_ + "aggregate.rs", r"enum_flags"),
            "enum-flags",
            None,
        ),
        (
            "#type alias / procedure type",
            "declaration-form",
            (P_ + "directive.rs", r"ExprKind::TypeDirective"),
            "type-directive-alias",
            None,
        ),
        (
            "dynamic array type `[..] T`",
            "type-form",
            ("crates/jaic-syntax/src/parser/expr.rs", r"ArrayKind::Dynamic|Dynamic"),
            "dynamic-array-type",
            None,
        ),
        (
            "slice type `[] T`",
            "type-form",
            ("crates/jaic-syntax/src/parser/expr.rs", r"ArrayKind::Slice|Slice"),
            "slice-type",
            None,
        ),
        (
            "fixed array type `[N] T`",
            "type-form",
            ("crates/jaic-syntax/src/parser/expr.rs", r"ArrayKind::Fixed|Fixed"),
            "fixed-array-type",
            None,
        ),
        (
            "pointer type `*T`",
            "type-form",
            ("crates/jaic-syntax/src/parser/expr.rs", r"UnOp::Star"),
            "pointer-type",
            None,
        ),
        (
            "#scope_file / #scope_export / #scope_module",
            "declaration-form",
            (P_ + "directive_stmt.rs", r"ScopeKind::File"),
            "scope-export-file",
            None,
        ),
        (
            "#string here-string",
            "literal-form",
            ("crates/jaic-syntax/src/lexer/here.rs", r"."),
            "here-string",
            None,
        ),
        (
            "#string,<language> here-string tag",
            "literal-form",
            ("crates/jaic-syntax/src/lexer/here.rs", r"LANGUAGE|language"),
            "here-string-language",
            None,
        ),
        (
            "#char literal",
            "literal-form",
            (P_ + "directive.rs", r"ExprKind::Char"),
            "heredoc-char",
            None,
        ),
        (
            "#expand macro",
            "declaration-form",
            (P_ + "procedure.rs", r"Expand"),
            "macro-expand",
            None,
        ),
        (
            "block comments (nested)",
            "lexical-form",
            ("crates/jaic-syntax/src/lexer", r"/\*"),
            "block-comment",
            None,
        ),
        (
            "note with arguments `@name(args)`",
            "note-form",
            ("crates/jaic-syntax/src/ast.rs", r"string_argument"),
            "note-with-args",
            None,
        ),
        (
            "struct member `#align`",
            "declaration-form",
            (P_ + "aggregate.rs", r"align"),
            "struct-member-align",
            None,
        ),
    ]
    for feat, kind, where, form, crx in forms:
        impl = (
            find_impl(where[1], [(where[0],)])
            if isinstance(where, tuple)
            else find_impl(where, GROUPS[:2])
        )
        add(
            feat,
            kind,
            impl,
            form=form,
            claim_rx=crx
            or (
                r"(?i)" + re.escape(feat.split()[0])
                if len(feat.split()[0]) > 4
                else None
            ),
        )

    # numeric literal forms
    for feat, rx, form, crx in [
        ("hex float literal `0h..`", r"0h|HexFloat|hex_float", "lit:hexfloat", r"\b0h"),
        ("hex literal `0x`", r"0x", "lit:hex", r"\b0x"),
        ("binary literal `0b`", r"0b", "lit:binary", r"\b0b"),
        ("digit separators `_`", r"b'_'", "lit:underscore-digits", r"underscore"),
    ]:
        add(
            feat,
            "literal-form",
            find_impl(rx, [("crates/jaic-syntax/src/lexer",)]),
            form=form,
            claim_rx=crx,
        )
    add(
        "string escapes",
        "literal-form",
        find_impl(r"escape", [("crates/jaic-syntax/src/lexer",)]),
        claim_rx=r"escape sequence",
    )

    # --- implicit lookups by name
    lang = read("crates/jaic/src/lang_items.rs")
    for const, name in re.findall(r'pub const (\w+): &str = "([^"]+)";', lang):
        if const in ("PRELUDE", "PRELOAD", "RUNTIME_SUPPORT", "TEMPORARY_STORAGE"):
            add(
                f"module {name}",
                "implicit-lookup",
                find_impl(r"\b" + const + r"\b"),
                tok=name,
                note="compiler loads or consults it by name",
            )
        elif const in ("ADDRESS", "BUILTIN"):
            add(
                f"record field {name}",
                "implicit-lookup",
                find_impl(r"record_fields::" + const + r"\b|" + q(name)),
                tok=name,
                note="jaic's own descriptor field",
            )
    for name in re.findall(r'=> "([A-Za-z_]+)",', lang):
        add(
            f"prelude type {name}",
            "implicit-lookup",
            find_impl(r"PreludeType::\w+"),
            tok=name,
            cite=cite_hit(name),
        )
    add(
        "Preload.FIRST_ADD_CONTEXT (base context members)",
        "implicit-lookup",
        find_impl(q("FIRST_ADD_CONTEXT")),
        tok="FIRST_ADD_CONTEXT",
        note="jaic's own",
    )
    add(
        "Context struct synthesised from #add_context",
        "implicit-lookup",
        find_impl(r"fn context_type"),
        tok="#add_context",
    )
    add(
        "Context.temporary_storage (compile-time temporary storage)",
        "implicit-lookup",
        find_impl(q("temporary_storage")),
        tok="temporary_storage",
    )
    for f in ("data", "original_data", "size", "original_size"):
        add(
            f"Temporary_Storage.{f}",
            "implicit-lookup",
            find_impl(r'\("' + f + r'", '),
            tok=f,
        )
    for f in (
        "DEFINE_SYSTEM_ENTRY_POINT",
        "DEFINE_INITIALIZATION",
        "ENABLE_BACKTRACE_ON_CRASH",
    ):
        add(
            f"Runtime_Support module parameter {f}",
            "implicit-lookup",
            find_impl(q(f)),
            tok=f,
            note="jaic's own parameter names",
        )
    add(
        "main (entry point procedure)",
        "implicit-lookup",
        find_impl(r'entry_point: "main"'),
        tok="main",
    )
    add(
        "entry_point_name (Build_Options)",
        "implicit-lookup",
        find_impl(q("entry_point_name")),
        tok="entry_point_name",
    )
    add(
        "for_expansion (looked up for `for x`)",
        "implicit-lookup",
        find_impl(q("for_expansion")),
        tok="for_expansion",
    )
    add(
        "it / it_index loop variables",
        "implicit-lookup",
        find_impl(q("it_index")),
        tok="it_index",
    )
    add(
        "initializer (Type_Info member)",
        "implicit-lookup",
        find_impl(q("initializer")),
        tok="initializer",
    )
    add(
        "polymorph_source_struct (Type_Info member)",
        "implicit-lookup",
        find_impl(q("polymorph_source_struct")),
        tok="polymorph_source_struct",
    )
    add(
        "Type_Info member lookups by name (typeinfo/views.rs)",
        "implicit-lookup",
        "crates/jaic/src/sema/typeinfo/views.rs:38",
        note="fields are set by name when building descriptors",
    )
    pn = read("crates/jaic/src/sema/private_names.rs")
    for const, name in re.findall(r'pub\(super\) const (\w+): &str = "([^"]+)"', pn):
        if name.startswith("__jaic"):
            add(
                name,
                "implicit-lookup",
                find_impl(r"\b" + const + r"\b"),
                note="jaic's own private name; not Jai surface",
                corpus_na=True,
            )
    add(
        "__arithmetic_overflow (Runtime_Support handler)",
        "implicit-lookup",
        find_impl(q("__arithmetic_overflow")),
        tok="__arithmetic_overflow",
    )
    add(
        "__runtime_info",
        "implicit-lookup",
        find_impl(q("__runtime_info")),
        tok="runtime_info",
    )
    add(
        "#asm instruction set (x64 / arm64 catalog)",
        "directive-body",
        "crates/jaic/src/sema/asm/catalog/forms.rs",
        tok="#asm",
        note="mnemonic-level catalog not enumerated row by row",
    )

    # --- intrinsic procedures
    intr = read("crates/jaic/src/sema/calls/intrinsics.rs")
    names = re.findall(r'^\s+"([a-z_0-9]+)"(?: \| "([a-z_0-9]+)")* =>', intr, re.M)
    for m in re.finditer(r'^\s+((?:"[a-z_0-9]+"(?: \| )?)+) =>', intr, re.M):
        for name in re.findall(r'"([a-z_0-9]+)"', m.group(1)):
            add(
                name,
                "intrinsic",
                find_impl(q(name), [("crates/jaic/src/sema/calls/intrinsics.rs",)]),
                tok=name,
                cite=cite_hit(name),
            )
    for _, name in enum_by_name(
        "crates/jaic/src/sema/calls/mod.rs", "enum OrderedAtomic by name"
    ):
        add(name, "intrinsic", find_impl(q(name)), tok=name, cite=cite_hit(name))
    add(
        "black_box",
        "intrinsic",
        find_impl(q("black_box")),
        tok="black_box",
        note="jaic's own",
    )

    # --- Compiler API: operations
    t = read("crates/jaic/src/build/public_api/mod.rs")
    block = t[t.index("pub enum Operation by name") : t.index("impl Operation")]
    for m in re.finditer(r'(\w+) = ((?:"[a-z_0-9]+"(?: \| )?)+),', block):
        names = re.findall(r'"([a-z_0-9]+)"', m.group(2))
        for name in names:
            own = name.startswith("jaic_") or name == "developer_debug"
            add(
                f"Compiler.{name}",
                "compiler-api",
                find_impl(
                    r"Operation::" + m.group(1) + r"\b",
                    [("crates/jaic/src/build/public_api",)],
                )
                or find_impl(q(name)),
                tok=name,
                cite=cite_hit(name),
                note="jaic's own" if own else "",
            )
    for name in ("__jaic_syntax_int", "__jaic_syntax_string", "__jaic_syntax_child"):
        add(
            name,
            "compiler-api",
            find_impl(q(name)),
            note="jaic's own #compiler primitive",
            corpus_na=True,
        )

    # --- Compiler API: Build_Options fields
    opt = read("crates/jaic/src/build/public_api/options.rs")
    fields = []
    for name in re.findall(r'"([a-z_]+(?:\.[a-z_0-9]+)?)"', opt):
        if name in ("kind", "workspace") or name in fields:
            continue
        if name.startswith("compile_time") or "_" in name or "." in name:
            fields.append(name)
    for name in fields:
        if "." in name and name.split(".")[0] not in (
            "llvm_options",
            "minimum_os_version",
        ):
            continue
        add(
            f"Build_Options.{name}",
            "build-option",
            find_impl(q(name), [("crates/jaic/src/build/public_api/options.rs",)]),
            tok=name.split(".")[-1],
            cite=cite_hit(name.split(".")[-1], "Compiler"),
        )
    enum_members = {
        "Output_Type": [
            "NO_OUTPUT",
            "EXECUTABLE",
            "DYNAMIC_LIBRARY",
            "STATIC_LIBRARY",
            "OBJECT_FILE",
        ],
        "Operating_System_Tag": [
            "NONE",
            "WINDOWS",
            "LINUX",
            "ANDROID",
            "MACOS",
            "WASM",
        ],
        "CPU_Tag": ["CUSTOM", "X64", "ARM64"],
        "Array_Bounds_Check": ["OFF", "ON", "ALWAYS"],
        "Check_Level (cast_bounds_check, arithmetic_overflow_check)": [
            "OFF",
            "NON_FATAL",
            "FATAL",
        ],
        "Runtime_Support_Definitions": [
            "AUTO",
            "ENTRY_POINT_AND_INIT",
            "ONLY_INIT",
            "OMIT",
        ],
        "Dead_Code_Elimination": ["NONE", "ALL", "MODULES_ONLY"],
        "Debug_Info": ["NONE", "DWARF", "CODEVIEW", "DEFAULT"],
        "Llvm_Bitcode_Optimization_Setting": [
            "UNSET",
            "O0",
            "O1",
            "O2",
            "O3",
            "OS",
            "OZ",
        ],
        "Llvm_Machine_Code_Optimization_Setting": [
            "UNSET",
            "NONE",
            "LESS",
            "DEFAULT",
            "AGGRESSIVE",
        ],
    }
    for en, members in enum_members.items():
        for mem in members:
            add(
                f"Build_Options enum {en}.{mem}",
                "build-option-value",
                find_impl(
                    r"\b"
                    + pascal(mem).replace("Macos", "MacOS").replace("Cpu", "CPU")
                    + r"\b",
                    [("crates/jaic/src/builtin_keys.rs",)],
                )
                or "crates/jaic/src/builtin_keys.rs",
                tok=mem,
                claim_tok=mem,
            )
    # --- Compiler API: messages
    for kind, rec in [
        ("EVENT_FILE", "Message_File"),
        ("EVENT_IMPORT", "Message_Import"),
        ("EVENT_TYPECHECKED", "Message_Typechecked"),
        ("EVENT_FAILED_IMPORT", "Message_Failed_Import"),
        ("EVENT_PHASE", "Message_Phase"),
        ("EVENT_COMPLETE", "Message_Complete"),
        ("EVENT_ERROR", "Message"),
        ("EVENT_DEBUG_DUMP", "Message_Debug_Dump"),
        ("EVENT_PERFORMANCE_REPORT", "Message_Performance_Report"),
    ]:
        add(
            f"compiler message {rec}",
            "compiler-api",
            find_impl(r"\b" + kind + r"\b", [("crates/jaic/src/build",)]),
            tok=rec,
            cite=cite_hit(rec),
            claim_tok=rec,
        )
    for name in (
        "declarations",
        "procedure_headers",
        "procedure_bodies",
        "structs",
        "others",
    ):
        add(
            f"Message_Typechecked.all.{name} (intercept flags)",
            "compiler-api",
            find_impl(
                r'\("' + name + r'", \d+\)',
                [("crates/jaic/src/build/public_api/messages.rs",)],
            ),
            tok=name,
        )
    add(
        "Message_Phase.phase values (3 pre-link, 4 post-link, 5 linking)",
        "compiler-api",
        "crates/jaic/src/build/public_api/messages.rs:111",
        tok="phase",
        claim_tok="phase",
    )
    add(
        "compiler_report / message_loop semantics (wait_for_message)",
        "compiler-api",
        find_impl(r"WaitForMessage"),
        tok="compiler_wait_for_message",
    )

    # --- diagnostics
    cat = read("crates/jaic-syntax/src/diagnostics/catalog.rs")
    area = None
    reject_form = {
        "place-directive": "rejected:place-directive",
        "foreign-library-directive": "rejected:foreign-library-directive",
        "unnamed-library-directive": "rejected:unnamed-library-directive",
        "float-exponent-without-fraction": "rejected:float-exponent-without-fraction",
        "struct-align-directive": "rejected:struct-align-directive",
        "for-over-array-literal": "rejected:for-over-array-literal",
        "target-features-directive": "rejected:target-features-directive",
        "push-context-without-block": "rejected:push-context-without-block",
        "main-returns-value": "rejected:main-returns-value",
        "caller-location-outside-default": "rejected:caller-location",
        "exists-on-expression": "rejected:exists-on-expression",
        "procedure-cast-to-integer": "rejected:procedure-cast-to-integer",
        "bare-procedure-type": "rejected:bare-procedure-type",
        "deprecated-backtick": "rejected:backtick",
    }
    rule_areas = {"leniencies", "checks"}
    for line in cat.split("\n"):
        m = re.match(r'\s+"([a-z_]+)" => \{', line)
        if m:
            area = m.group(1)
            continue
        m = re.match(
            r'\s+(?:#\[[^\]]*\]\s*)*([A-Z][A-Za-z0-9]*) = "([a-z0-9-]+)", (Error|Warning)',
            line,
        )
        if not m or not area:
            continue
        variant, name, sev = m.groups()
        impl = find_impl(
            r"Code::" + variant + r"\b",
            [
                ("crates/jaic-syntax/src/parser", "crates/jaic-syntax/src/lexer"),
                ("crates/jaic/src/sema",),
                ("crates/jaic/src/build", "crates/jaic/src"),
                ("crates/jaic-syntax/src",),
            ],
        )
        kind = (
            "rejection"
            if area == "leniencies"
            else ("diagnostic-rule" if area in rule_areas else "diagnostic")
        )
        form = reject_form.get(name)
        c_n, c_ex = corpus_hit(None, form) if form else (0, "")
        if area == "leniencies":
            ev = "corpus-uses-rejected-form" if c_n else "none-uses-rejected-form"
            note = f"{sev}; area={area}; rejects a construct" + (
                f"; corpus files using the rejected spelling: {c_n}"
                if form
                else "; no spelling search"
            )
            rows.append(
                dict(
                    feature=f"[{name}]",
                    kind=kind,
                    impl=impl,
                    evidence=ev,
                    corpus_files=c_n,
                    corpus_example=c_ex,
                    claims=0,
                    claim_example="",
                    ocr=0,
                    ocr_example="",
                    citations=0,
                    citation_example="",
                    note=note,
                )
            )
        else:
            rows.append(
                dict(
                    feature=f"[{name}]",
                    kind=kind,
                    impl=impl,
                    evidence="n/a" if kind == "diagnostic" else "see-feature",
                    corpus_files=0,
                    corpus_example="",
                    claims=0,
                    claim_example="",
                    ocr=0,
                    ocr_example="",
                    citations=0,
                    citation_example="",
                    note=f"{sev}; area={area}",
                )
            )

    # --- jaic's own surface: build settings and tools
    overrides = {
        "@GrowsArray": "crates/jailint/src/rules/lifetime_summary/contracts.rs:105",
        "dot cast `x.(T)`": "crates/jaic-syntax/src/parser/expr.rs:376",
    }
    for r in rows:
        r["impl"] = r["impl"] or overrides.get(r["feature"], "")
        if not r["impl"] and r["kind"].startswith("diagnostic"):
            r["impl"] = "outside crates/jaic and crates/jaic-syntax (tool crates)"
        elif not r["impl"]:
            r["impl"] = "none found (lexicon table only)"

    cols = [
        "feature",
        "kind",
        "impl",
        "evidence",
        "corpus_files",
        "corpus_example",
        "claims",
        "claim_example",
        "ocr",
        "ocr_example",
        "citations",
        "citation_example",
        "note",
    ]
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    with open(OUT, "w", encoding="utf-8") as f:
        f.write("\t".join(cols) + "\n")
        for r in rows:
            f.write(
                "\t".join(str(r[c]).replace("\t", " ").replace("\n", " ") for c in cols)
                + "\n"
            )
    print(len(rows), "rows;", n_claims, "claims")


if __name__ == "__main__":
    main()
