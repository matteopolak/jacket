#!/usr/bin/env python3
"""Compare the layouts of a module's public records with those of another checkout, target by target.

For each target it compiles a program that imports the module and prints, at compile time, the size of every public
struct and union and the offset and size of each member. The names come from tools/bindings/public_names.py.

    python3 tools/bindings/record_layouts.py Curl --against <checkout of the old revision>
    python3 tools/bindings/record_layouts.py Curl --against <checkout> --target i686-unknown-linux-gnu

A record that only one side has, and one whose layout differs, is printed with both layouts.

Exit status: 0 the same, 1 something differs or a program does not compile.
"""

import argparse
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from bindings import public_names
from toolkit.repo import ROOT, cargo_binary

TARGETS = {
    "x86_64-unknown-linux-gnu": "linux", "aarch64-unknown-linux-gnu": "linux", "i686-unknown-linux-gnu": "linux",
    "armv7-unknown-linux-gnueabihf": "linux", "powerpc64-unknown-linux-gnu": "linux", "s390x-unknown-linux-gnu": "linux",
    "x86_64-pc-windows-msvc": "windows", "aarch64-apple-darwin": "macos", "aarch64-apple-ios": "ios",
    "aarch64-linux-android": "android",
}
RECORD = re.compile(r"^(?:\[[^\]]*\] )?([A-Za-z_]\w*) :: (?:struct|union)\b(?!\s*\()")

SHOW = """
show :: (name: string, info: *Type_Info) {
    print("% %", name, info.runtime_size);
    if info.type == .STRUCT {
        record := cast(*Type_Info_Struct) info;
        for record.members if !(it.flags & .CONSTANT) print(" %@%:%", it.name, it.offset_in_bytes, it.type.runtime_size);
    }
    print("\\n");
}
"""


def records(root: Path, module: str, system: str) -> list[str]:
    """The names of the public structs and unions of the module `module` of the checkout `root` on `system`."""
    names = public_names.public_names(root, f"stdlib/{module}", system)
    return [name for name, texts in names.items() if any(RECORD.match(text) for text in texts)]


def layouts(root: Path, jaic: Path, module: str, names: list[str], target: str, work: Path) -> dict[str, str]:
    """The layout of each of `names` in the module of the checkout `root`, as `target` has it."""
    # A name comes from every `#if` branch of the module's text, so a record this target lacks is left out.
    shows = "".join(f'    #if #exists({name}) show("{name}", type_info({name}));\n' for name in names)
    program = work / "layouts.jai"
    program.write_text(f'#import "Basic";\n#import "{module}";\n{SHOW}\n#run {{\n{shows}}}\n\nmain :: () {{}}\n',
                       encoding="utf-8")
    done = subprocess.run([str(jaic), "-check", "-target", target, str(program)], capture_output=True, text=True,
                          encoding="utf-8", env=os.environ | {"JAIC_STDLIB": str(root / "stdlib")})
    if done.returncode:
        raise RuntimeError(done.stdout + done.stderr)
    return {line.split(" ", 1)[0]: line.split(" ", 1)[1] for line in done.stdout.splitlines() if " " in line}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("module", help="the module's name, as a program imports it")
    parser.add_argument("--against", type=Path, required=True, help="a checkout holding the module as it was")
    parser.add_argument("--target", action="append", choices=TARGETS, help="default: all")
    parser.add_argument("--jaic", type=Path)
    args = parser.parse_args()
    jaic = (args.jaic or cargo_binary("jaic")).resolve()
    failed = False
    with tempfile.TemporaryDirectory(prefix="record-layouts-") as work:
        for target in args.target or TARGETS:
            system = TARGETS[target]
            try:
                old_root, now_root = args.against.resolve(), ROOT
                old_names = records(old_root, args.module, system)
                now_names = records(now_root, args.module, system)
                old = layouts(old_root, jaic, args.module, old_names, target, Path(work))
                now = layouts(now_root, jaic, args.module, now_names, target, Path(work))
            except RuntimeError as error:
                print(f"{target}: does not compile\n{error}")
                failed = True
                continue
            different = [name for name in sorted(old.keys() | now.keys()) if old.get(name) != now.get(name)]
            print(f"{target}: {len(old)} records before, {len(now)} after, {len(different)} differ")
            for name in different:
                print(f"  {name}\n    - {old.get(name, 'not there')}\n    + {now.get(name, 'not there')}")
            failed |= bool(different)
    return int(failed)


if __name__ == "__main__":
    sys.exit(main())
