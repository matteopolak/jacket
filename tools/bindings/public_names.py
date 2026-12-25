#!/usr/bin/env python3
"""List the public names of a module as one system sees them, or how two such lists differ.

It reads the text: `#load`, `using X :: #import` of a module of the repository, the scopes and `#if OS` blocks. A block
under any other condition is listed with its condition. It is for comparing a module before and after a change to where
its declarations come from, not for checking that a program compiles.

    python3 tools/bindings/public_names.py stdlib/Curl --os linux
    python3 tools/bindings/public_names.py stdlib/Curl --os linux --against <checkout of the old revision>

With `--against`, each name removed, added or changed is printed, the old text first.

Exit status: 0 listed or no difference, 1 the lists differ.
"""

import argparse
import re
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.repo import ROOT

SYSTEMS = {"linux": "LINUX", "windows": "WINDOWS", "macos": "MACOS", "ios": "IOS", "android": "ANDROID", "wasm": "WASM"}
TOKEN = re.compile(r'"(?:\\.|[^"\\\n])*"|//[^\n]*|/\*|\*/|.', re.S)


def code_of(text: str) -> str:
    """`text` without its comments; block comments nest.

    >>> code_of('a :: "//x"; // y\\n/* /* */ */b;')
    'a :: "//x"; \\nb;'
    """
    out, depth = [], 0
    for token in TOKEN.findall(text):
        if token == "/*":
            depth += 1
        elif token == "*/":
            depth -= 1
        elif not depth and not token.startswith("//"):
            out.append(token)
    return "".join(out)


def statements(code: str) -> list[str]:
    """The statements at the outer level of `code`: each ends at its `;`, or at the `}` that closes its block.

    >>> statements('a :: 1;\\nS :: struct { x: int; }\\n#scope_file\\nb :: 2;')
    ['a :: 1', 'S :: struct { x: int; }', '#scope_file', 'b :: 2']
    """
    found, start, depth = [], 0, 0
    tokens = list(re.finditer(r'"(?:\\.|[^"\\\n])*"|#scope_\w+|[{}()\[\];]', code))
    for match in tokens:
        token, end = match.group(), match.end()
        if token.startswith("#scope_") and not depth:
            found += [code[start : match.start()], token]
            start = end
        elif token in "{([":
            depth += 1
        elif token in "})]":
            depth -= 1
            if token == "}" and not depth and not re.match(r"\s*(;|else\b|@|#foreign|#elsewhere)", code[end:]):
                found.append(code[start:end])
                start = end
        elif token == ";" and not depth:
            found.append(code[start : match.start()])
            start = end
    found.append(code[start:])
    return [s.strip() for s in found if s.strip()]


def block(text: str) -> tuple[str, str]:
    """The contents of the braces `text` starts with, and what follows them."""
    depth = 0
    for match in re.finditer(r'"(?:\\.|[^"\\\n])*"|[{}]', text):
        depth += {"{": 1, "}": -1}.get(match.group(), 0)
        if not depth:
            return text[1 : match.start()], text[match.end() :].strip()
    raise ValueError(f"unclosed block: {text[:60]}")


def holds(condition: str, system: str) -> bool | None:
    """Whether `condition` holds on `system`, or None when it asks about more than the system.

    >>> holds("OS == .LINUX || OS == .MACOS", "MACOS"), holds("OS != .WINDOWS", "LINUX"), holds("CPU == .X64", "LINUX")
    (True, True, None)
    """
    expression = re.sub(r"OS\s*(==|!=)\s*\.(\w+)", lambda m: str((m[2] == system) == (m[1] == "==")), condition)
    expression = expression.replace("||", " or ").replace("&&", " and ")
    if not re.fullmatch(r"(?:True|False|\bor\b|\band\b|[()\s])+", expression):
        return None
    return bool(eval(expression))  # only True, False, `or`, `and` and parentheses reach here


class Reader:
    def __init__(self, root: Path, system: str):
        self.root, self.system, self.names = root, system, {}

    def add(self, name: str, text: str, condition: str) -> None:
        text = " ".join(text.split())
        text = re.sub(r'(#foreign|#elsewhere) \w+', r"\1", text)
        self.names.setdefault(name, []).append(f"[{condition}] {text}" if condition else text)

    def module(self, folder: Path) -> None:
        self.file(folder / "module.jai")

    def file(self, path: Path, condition: str = "") -> None:
        self.run(code_of(path.read_text(encoding="utf-8")), path, condition)

    def imported(self, name: str) -> Path | None:
        return next((self.root / base / name for base in ("stdlib", "bindings/any")
                     if (self.root / base / name / "module.jai").is_file()), None)

    def run(self, code: str, path: Path, condition: str) -> None:
        public = True
        for statement in statements(code):
            if statement.startswith("#scope_"):
                public = statement == "#scope_export"
            elif found := re.match(r"#if\s+(.*?)\s*(?=\{|#)", statement, re.S):
                self.branch(found[1], statement[found.end() :], path, condition, public)
            elif found := re.match(r'#load\s+"([^"]+)"', statement):
                if public:
                    self.file(path.parent / found[1], condition)
            elif found := re.match(r'using(?:,except\([^)]*\))?\s+\w+\s*::\s*#import\s+"([^"]+)"', statement):
                if folder := self.imported(found[1]):
                    self.module(folder)
            elif statement.startswith("#module_parameters"):
                self.add("#module_parameters", statement, condition)
            elif public and (found := re.match(r"(?:using\s+)?([A-Za-z_]\w*)\s*:", statement)):
                if not re.search(r"::\s*#(system_)?library", statement):
                    self.add(found[1], statement, condition)

    def branch(self, test: str, rest: str, path: Path, condition: str, public: bool) -> None:
        if rest.startswith("{"):
            then, rest = block(rest)
        else:
            then, rest = rest, ""
        other = rest.removeprefix("else").strip()
        if other.startswith("{"):
            other = block(other)[0]
        value = holds(test, self.system)
        prefix = "" if public else "#scope_file\n"
        for part, taken, label in ((then, value, test), (other, None if value is None else not value, f"!({test})")):
            if taken is False or not part.strip():
                continue
            inner = label if value is None else ""
            self.run(prefix + part, path, " && ".join(filter(None, [condition, inner])))


def public_names(root: Path, module: str, system: str) -> dict[str, list[str]]:
    reader = Reader(root, SYSTEMS[system])
    reader.module(root / module)
    return {name: sorted(texts) for name, texts in sorted(reader.names.items())}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("module", help="the module's folder, below the repository")
    parser.add_argument("--os", choices=SYSTEMS, default="linux", dest="system")
    parser.add_argument("--against", type=Path, help="a checkout holding the module as it was")
    args = parser.parse_args()
    now = public_names(ROOT, args.module, args.system)
    if args.against is None:
        print("\n".join(text for texts in now.values() for text in texts))
        return 0
    old = public_names(args.against.resolve(), args.module, args.system)
    different = [name for name in sorted(old.keys() | now.keys()) if old.get(name) != now.get(name)]
    for name in different:
        kind = "removed" if name not in now else "added" if name not in old else "changed"
        print(f"{kind} {name}")
        print("".join(f"  - {text}\n" for text in old.get(name, [])), end="")
        print("".join(f"  + {text}\n" for text in now.get(name, [])), end="")
    print(f"{len(old)} names before, {len(now)} after, {len(different)} differ")
    return 1 if different else 0


if __name__ == "__main__":
    sys.exit(main())
