#!/usr/bin/env python3
"""Generate Jai programs of a requested size N in shapes that expose work growing faster than linearly.

    python3 tools/bench/scalegen.py --shape waiting_lookups --size 400 --out /tmp/scale

`tools/bench/benchgen.py` writes programs shaped like real code at a few fixed sizes, where a quadratic term hides in
the noise. Each shape here repeats one construct N times, so the compiler's cost for it should grow in step with
N; `tools/bench/scaling.py` measures several sizes and fits the exponent. A shape's `floor` is the size whose
fixed cost (standard library, start-up) is subtracted before the fit; `limit` is the exponent it may not exceed
and `why` says what it guards. `SHAPES` lists them; `write(shape, size, directory)` writes one program.
"""

from __future__ import annotations

import argparse
from dataclasses import dataclass, field
from pathlib import Path
from typing import Callable

import sys

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from bench import benchgen

DEFAULT_LIMIT = 1.3


@dataclass(frozen=True)
class Shape:
    name: str
    make: Callable[[int], dict[str, str]]
    why: str
    # Smallest size measured; the largest is `sizes[-1]`. Sizes double.
    base: int = 100
    steps: int = 3
    # The size whose cost is taken as the fixed part.
    floor: int = 0
    # The entry file and extra jaic arguments (a build program runs as it is, a plain program is checked).
    entry: str = "main.jai"
    args: tuple[str, ...] = field(default=("-check",))
    limit: float = DEFAULT_LIMIT
    # Why a limit above `DEFAULT_LIMIT` is allowed; required then. It names the growth that is known and logged.
    bound: str = ""
    # A language-server shape: the scenario of `examples/lsp_scaling.rs` it runs on `entry`, and the 1-based
    # line it edits (a function of the generated files). None for a compile.
    scenario: str | None = None
    line: Callable[[dict[str, str]], int] | None = None

    def sizes(self) -> list[int]:
        return [self.base << step for step in range(self.steps + 1)]


def lines(items) -> str:
    return "".join(f"{item}\n" for item in items)


# A build program that builds `main.jai` of its own folder in an intercepted workspace and reads its messages.
# `modules` adds that folder's `modules` directory to the import path. `on_typechecked` runs per
# `Message_Typechecked` after the declarations are counted (`typechecked`, `w` and `count` are in scope).
META = """#import "Basic";
#import "Compiler";

build :: () {
    set_build_options_dc(.{ do_output = false });

    w := compiler_create_workspace("program");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    import_path: [..] string;
    array_add(*import_path, ..options.import_path);
    array_add(*import_path, tprint("%/modules", #filepath));
    options.import_path = import_path;
    set_build_options(options, w);

    compiler_begin_intercept(w);
    add_build_file(tprint("%/main.jai", #filepath), w);

    count, seen := 0;
    while true {
        message := compiler_wait_for_message();
        if message.workspace != w continue;
        if message.kind == .TYPECHECKED {
            typechecked := cast(*Message_Typechecked) message;
            count += 1;
            for typechecked.declarations seen += 1;
@ON_TYPECHECKED@
        }
        if message.kind == .COMPLETE break;
    }
    compiler_end_intercept(w);
    print("typechecked messages: %, declarations: %\\n", count, seen);
}

#run build();
"""


# Each message adds a procedure, whose typechecking is the next message: n messages in a row.
CHAIN = (
    '            if count <= @N@ add_build_string(tprint("chain_% :: () -> s64 { return %; }", count, count), w);'
)


def meta(on_typechecked: str = "") -> str:
    return META.replace("@ON_TYPECHECKED@\n", on_typechecked + "\n" if on_typechecked else "")


def main_calling(imports: str, calls: list[str]) -> str:
    body = lines(f"    total += {call};" for call in calls)
    return f'{imports}#import "Basic";\n\nmain :: () {{\n    total: s64;\n{body}    print("%\\n", total);\n}}\n'


# ---- shapes -------------------------------------------------------------------------------------------


def waiting_lookups(n: int) -> dict[str, str]:
    """One conditional that waits for a name nothing declares, and n lookups in its module."""
    module = "LATE_ENABLED :: #exists(LATE) && LATE;\n\n#if LATE_ENABLED {\n    extra :: 1;\n}\n\n"
    module += lines(f"step_{i} :: (x: s64) -> s64 {{ return x + {i}; }}" for i in range(n))
    calls = [f"step_{i}(total)" for i in range(n)]
    return {
        "modules/Waits/module.jai": module,
        "main.jai": main_calling('#import "Waits";\n', calls),
        "meta.jai": meta(),
    }


def waiting_poly(n: int) -> dict[str, str]:
    """A conditional waiting on a name, and n lookups in its module interleaved with n struct instantiations."""
    module = "LATE_ENABLED :: #exists(LATE) && LATE;\n\n#if LATE_ENABLED {\n    extra :: 1;\n}\n\n"
    module += "Box :: struct (T: Type) { value: T; }\n"
    module += lines(f"step_{i} :: (x: s64) -> s64 {{ return x + {i}; }}" for i in range(n))
    body = []
    for i in range(n):
        body.append(f"    item_{i}: Box(Kind_{i});")
        body.append(f"    total += step_{i}(total) + item_{i}.value.v;")
    program = lines(f"Kind_{i} :: struct {{ v: s64; }}" for i in range(n))
    program += f'#import "Waits";\n#import "Basic";\n\nmain :: () {{\n    total: s64;\n{lines(body)}    print("%\\n", total);\n}}\n'
    return {"modules/Waits/module.jai": module, "main.jai": program, "meta.jai": meta()}


def waiting_many(n: int) -> dict[str, str]:
    """n conditionals waiting for names the build program adds after a chain of n typechecked messages, in a module
    imported before the one n lookups find their names in, so each lookup misses in the first."""
    waits = lines(f"#if #exists(LATE_{i}) {{\n    extra_{i} :: {i};\n}}" for i in range(n)) or "none :: 0;\n"
    other = lines(f"step_{i} :: (x: s64) -> s64 {{ return x + {i}; }}" for i in range(n))
    late = "\\n".join(f"LATE_{i} :: {i};" for i in range(n))
    add = CHAIN.replace("@N@", str(n))
    if n:
        add += f'\n            if count == {n} add_build_string("{late}", w);'
    calls = [f"step_{i}(total)" for i in range(n)]
    return {
        "modules/Waits/module.jai": waits,
        "modules/Other/module.jai": other,
        "main.jai": main_calling('#import "Waits";\n#import "Other";\n', calls),
        "meta.jai": meta(add),
    }


def exists_checks(n: int) -> dict[str, str]:
    """n `#exists` checks of names that exist and n of names that do not."""
    out = [f"helper_{i} :: (x: s64) -> s64 {{ return x + {i}; }}" for i in range(n)]
    out += [f"HAS_{i} :: #exists(helper_{i});" for i in range(n)]
    out += [f"MISSING_{i} :: #exists(missing_{i});" for i in range(n)]
    sums = [f"cast(s64) HAS_{i} + cast(s64) MISSING_{i}" for i in range(n)]
    return {"main.jai": lines(out) + main_calling("", sums)}


def message_loop(n: int) -> dict[str, str]:
    """A build program that reads n `Message_Typechecked` messages and adds a string for each."""
    program = lines(f"proc_{i} :: () -> s64 {{ return {i}; }}" for i in range(n))
    program += '#import "Basic";\n\nmain :: () { print("%\\n", 0); }\n'
    add = CHAIN.replace("@N@", str(n))
    return {"main.jai": program, "meta.jai": meta(add)}


def type_table_waiting(n: int) -> dict[str, str]:
    """n instances of a polymorphic struct whose `#modify` reads the type table, which every instance rebuilds, and
    n structs whose member type the build program declares after a chain of n messages, so every rebuild lays
    them out and fails."""
    program = '#import "Compiler";\n\n'
    program += lines(f"Holder_{i} :: struct {{ a: s64; b: Later; }}" for i in range(n))
    program += (
        "has_types :: () -> bool { return get_type_table().count > 0; }\n\n"
        "Table_Sized :: struct(N: s64) #modify { return has_types(); } { items: [N] s64; }\n\n"
        "warm :: #run has_types();\n\n"
    )
    program += lines(f"instance_{i}: Table_Sized({i + 1});" for i in range(n))
    add = CHAIN.replace("@N@", str(n)) + f'\n            if count == {n} add_build_string("Later :: s64;", w);'
    return {"main.jai": program + "main :: () {}\n", "meta.jai": meta(add)}


def struct_layouts(n: int) -> dict[str, str]:
    """n structs whose layout waits for a type the build program adds after a chain of n typechecked messages."""
    program = lines(f"Holder_{i} :: struct {{ late: Late_{i}; value: s64; }}" for i in range(n))
    uses = [f"size_of(Holder_{i})" for i in range(n)]
    late = "\\n".join(f"Late_{i} :: struct {{ a: s64; b: s64; }}" for i in range(n))
    add = CHAIN.replace("@N@", str(n))
    if n:
        add += f'\n            if count == {n} add_build_string("{late}", w);'
    return {"main.jai": program + main_calling("", uses), "meta.jai": meta(add)}


def polymorphs(n: int) -> dict[str, str]:
    """n instantiations of a polymorphic procedure and of a polymorphic struct."""
    out = [
        "Box :: struct (T: Type) { value: T; }",
        "wrap :: (x: $T) -> T { return x; }",
        'unbox :: (b: Box($T)) -> T { return b.value; }',
        "",
    ]
    out += [f"Item_{i} :: struct {{ a: s64; b: s32; }}" for i in range(n)]
    out.append('#import "Basic";\n\nmain :: () {\n    total: s64;')
    for i in range(n):
        out.append(f"    box_{i}: Box(Item_{i});")
        out.append(f"    box_{i}.value = wrap(Item_{i}.{{ a = {i} }});")
        out.append(f"    total += unbox(box_{i}).a;")
    out.append('    print("%\\n", total);\n}')
    return {"main.jai": lines(out)}


def load_deep(n: int) -> dict[str, str]:
    """A chain of n files, each loading the next."""
    files = {}
    for i in range(n):
        load = f'#load "chain_{i + 1}.jai";\n' if i + 1 < n else ""
        files[f"chain_{i}.jai"] = f"{load}link_{i} :: () -> s64 {{ return {i}; }}\n"
    calls = [f"link_{i}()" for i in range(n)]
    loader = '#load "chain_0.jai";\n' if n else ""
    files["main.jai"] = main_calling(loader, calls)
    return files


def load_wide(n: int) -> dict[str, str]:
    """n files loaded by one file, three procedures each."""
    files = {}
    for i in range(n):
        files[f"part_{i}.jai"] = lines(
            f"part_{i}_{k} :: (x: s64) -> s64 {{ return x + {k}; }}" for k in range(3)
        )
    loads = lines(f'#load "part_{i}.jai";' for i in range(n))
    files["main.jai"] = main_calling(loads, [f"part_{i}_{k}(total)" for i in range(n) for k in range(3)])
    return files


def overloads(n: int) -> dict[str, str]:
    """n procedures sharing a name, and a call to each."""
    out = [f"Kind_{i} :: struct {{ v: s64; }}" for i in range(n)]
    out += [f"area :: (x: Kind_{i}) -> s64 {{ return x.v + {i}; }}" for i in range(n)]
    calls = [f"area(Kind_{i}.{{ v = {i} }})" for i in range(n)]
    return {"main.jai": lines(out) + main_calling("", calls)}


def run_layout_checks(n: int) -> dict[str, str]:
    """One `#run` of n blocks that check a struct's member offsets and size, as generated bindings write them."""
    out = [f"Record_{i} :: struct {{ a: s64; b: s32; c: s32; }}" for i in range(n)]
    out += ['#import "Basic";', "", "#run {"]
    for i in range(n):
        out += [
            "    {",
            f"        info := type_info(Record_{i});",
            "        for info.members {",
            "            if it.name == {",
            '                case "b";',
            f'                    assert(it.offset_in_bytes == 8, "Record_{i}.b has offset % instead of 8", it.offset_in_bytes);',
            "            }",
            "        }",
            f'        assert(size_of(Record_{i}) == 16, "Record_{i} has size % instead of 16", size_of(Record_{i}));',
            "    }",
        ]
    out += ["}", "", "main :: () {}"]
    return {"main.jai": lines(out)}


def long_file(n: int) -> dict[str, str]:
    """A corpus-shaped file of n lines (`tools/bench/benchgen.py`)."""
    return benchgen.generate(max(n, 1), 1, 1)


def long_body(n: int) -> dict[str, str]:
    """One procedure with n locals, each read by the next."""
    body = lines(f"    v_{i} := {'v_' + str(i - 1) + ' + ' if i else ''}{i};" for i in range(n))
    last = f"v_{n - 1}" if n else "0"
    return {"main.jai": f'#import "Basic";\n\nmain :: () {{\n{body}    print("%\\n", {last});\n}}\n'}


def constant_tables(n: int) -> dict[str, str]:
    """Constant tables of n elements that hold pointers: structs written out, strings, structs with a default, and the
    members of a type."""
    out = ['#import "Basic";', "", "Row :: struct { name: string; value: s64; }",
           'Named :: struct { name := "unnamed"; value: s64; }', "", "rows :: Row.["]
    out += [f'    .{{"row_{i}", {i}}},' for i in range(n + 1)]
    out += ["];", "names :: string.["]
    out += [f'    "name_{i}",' for i in range(n + 1)]
    out += ["];", f"named: [{n + 1}] Named;", "Wide :: struct {"]
    out += [f"    member_{i}: s64;" for i in range(n + 1)]
    out += ["}", "", "main :: () {",
            '    print("% % % %\\n", rows[0].name, names[0], named[0].name, type_info(Wide).members.count);', "}"]
    return {"main.jai": lines(out)}


def find_line(files: dict[str, str], name: str, marker: str, nth: float = 0.5) -> int:
    """The 1-based number of the line of `name` holding `marker` that sits `nth` of the way through the matches."""
    found = [i for i, text in enumerate(files[name].split("\n"), 1) if marker in text]
    return found[int(len(found) * nth)] if found else 1


def lsp_edit_long_file(n: int) -> dict[str, str]:
    return long_file(n)


def lsp_navigate(n: int) -> dict[str, str]:
    """n procedures in ten loaded files and a call to each from `main`, one hover and definition per call."""
    files = {}
    for part in range(10):
        files[f"part_{part}.jai"] = lines(f"step_{i} :: (x: s64) -> s64 {{ return x + {i}; }}" for i in range(part, n, 10))
    loads = lines(f'#load "part_{part}.jai";' for part in range(10))
    files["main.jai"] = main_calling(loads, [f"step_{i}(total)" for i in range(n)])
    return files


def lsp_completion(n: int) -> dict[str, str]:
    """n names in one scope and a body where ten completions are asked."""
    out = [f"global_{i} :: {i};" for i in range(n)]
    out.append('#import "Basic";\n\nmain :: () {\n    total: s64;\n    total += global_0;\n    print("%\\n", total);\n}')
    return {"main.jai": lines(out)}


def lsp_build_program(n: int) -> dict[str, str]:
    """A project whose build program reads every typechecked message and adds a string for each, and an edit in
    the program it builds."""
    files = message_loop(n)
    files["first.jai"] = files.pop("meta.jai")
    files["main.jai"] = files["main.jai"].replace("main :: () {", "main :: () {\n    total: s64;\n    total += 1;", 1)
    return files


SHAPES: list[Shape] = [
    Shape("waiting_lookups", waiting_lookups, "a conditional waiting on a name, re-checked by every lookup in its module "
          "while a build program reads the typechecked messages", base=400, floor=5, steps=2, entry="meta.jai", args=()),
    Shape("waiting_poly", waiting_poly, "a waiting conditional re-checked by lookups between struct instantiations",
          base=200, floor=5, steps=2, entry="meta.jai", args=()),
    Shape("waiting_many", waiting_many, "n conditionals waiting on names a build program adds, re-checked by n lookups",
          base=800, floor=5, entry="meta.jai", args=()),
    Shape("exists_checks", exists_checks, "`#exists` checks of present and absent names", base=400),
    Shape("message_loop", message_loop, "a build program reading every typechecked message and adding a string for each",
          base=400, floor=5, steps=2, entry="meta.jai", args=()),
    Shape("type_table_waiting", type_table_waiting, "type table rebuilds that lay out structs waiting on a name again "
          "and again", base=50, floor=2, entry="meta.jai", args=()),
    Shape("struct_layouts", struct_layouts, "struct layouts that fail until a build program adds a field type, "
          "redone by every lookup", base=200, floor=5, steps=2, entry="meta.jai", args=()),
    Shape("polymorphs", polymorphs, "instantiations of a polymorphic procedure and struct", base=200),
    Shape("load_deep", load_deep, "a chain of files each loading the next", base=200),
    Shape("load_wide", load_wide, "one file loading many files", base=400),
    Shape("overloads", overloads, "calls resolved among procedures sharing one name", base=200),
    Shape("long_file", long_file, "one long corpus-shaped file", base=4000, floor=500),
    Shape("run_layout_checks", run_layout_checks,
          "one `#run` holding a layout check for each of n structs, as generated bindings write them", base=150),
    Shape("long_body", long_body, "one procedure with a long run of locals", base=1000),
    Shape("constant_tables", constant_tables, "constant tables whose elements hold pointers, and the type information "
          "of a struct with many members", base=1000),
]
SHAPES += [
    Shape("lsp_edit_long_file", lsp_edit_long_file, "an edit and its requests in one long file", base=1000, floor=250,
          scenario="edit", line=lambda files: find_line(files, "main.jai", "    local_acc := 0;"), steps=2),
    Shape("lsp_navigate", lsp_navigate, "hover and definition at every call of a large project", base=800,
          scenario="navigate", line=lambda files: 1, steps=2),
    Shape("lsp_completion", lsp_completion, "completion in a scope of many names", base=2000, scenario="completion",
          line=lambda files: find_line(files, "main.jai", "total += global_0"), steps=2),
    Shape("lsp_build_program", lsp_build_program, "an edit in a project whose build program reads every message",
          base=800, scenario="edit", line=lambda files: find_line(files, "main.jai", "total += 1"), steps=2),
]
BY_NAME = {shape.name: shape for shape in SHAPES}


def write(shape: Shape, size: int, directory: Path) -> Path:
    """Write `shape` at `size` into `directory`; returns the entry file's path."""
    for name, text in shape.make(size).items():
        path = directory / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
    return directory / shape.entry


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--shape", choices=sorted(BY_NAME), required=True)
    parser.add_argument("--size", type=int, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    print(write(BY_NAME[args.shape], args.size, args.out))


if __name__ == "__main__":
    main()
