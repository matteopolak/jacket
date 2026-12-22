"""A generated multi-entry project like the one in issue 101, for the `startup` benchmark.

`jacket.toml` names `entries` programs. All but the last are build metaprograms that run a compiler
message loop and add generated code (`add_build_string`), as code generation plugins do; the last is a
plain host entry. Each program is a tools/bench/benchgen.py program split over `files` parts in its own folder.
`tests/` holds `tests` small test programs, which `jacket test` builds as entries of their own.

The document an editor opens first is the middle part of the first program, with one type error
appended (`BENCH_WRONG`), so the benchmark can tell when compiler diagnostics reach it.
"""
from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path

from bench import benchgen

TYPE_ERROR = 'BENCH_WRONG : int : "not an int";\n'
ERROR_NAME = 'BENCH_WRONG'

BUILD = '''#import "Basic";
#import "Compiler";

// A build metaprogram with a message loop, as a code generation plugin has.
#run build();

build :: () {
    set_build_options_dc(.{do_output = false});
    w := compiler_create_workspace("%(name)s");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_file(tprint("%%main.jai", #filepath), w);
    add_build_file(tprint("%%glue.jai", #filepath), w);
    add_build_string(GENERATED, w);
    generated := 0;
    while true {
        message := compiler_wait_for_message();
        if message.kind == {
            case .TYPECHECKED;
                generated += 1;
            case .COMPLETE;
                break;
        }
    }
    compiler_end_intercept(w);
}

GENERATED :: #string END
%(generated)s
END
'''

GLUE = '''// Uses what the build metaprogram generated.
%(name)s_generated_total :: () -> int {
    total := 0;
%(sum)s
    return total;
}
'''


@dataclass(frozen=True)
class Shape:
    """The size of the project: these numbers alone decide its contents."""
    entries: int = 4
    lines: int = 20_000
    files: int = 12
    tests: int = 12
    test_lines: int = 1_500
    generated: int = 40

    def key(self) -> str:
        return f'{self.entries}x{self.lines // 1000}k-{self.tests}t'


@dataclass(frozen=True)
class Project:
    root: Path
    entries: tuple[Path, ...]
    tests: tuple[Path, ...]
    document: Path
    small: Path
    """A small file of the first program, for the main loop's pings."""
    sources: int


def generated_code(name: str, count: int) -> tuple[str, str]:
    """(the string the metaprogram adds, the glue procedure that reads it)."""
    decls = '\n'.join(f'{name}_table_{i} :: {i * 7 + 3};' for i in range(count))
    total = '\n'.join(f'    total += {name}_table_{i};' for i in range(count))
    return decls, total


def write(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding='utf-8')


def generate(root: Path, shape: Shape) -> Project:
    entries: list[Path] = []
    first_parts: list[Path] = []
    sources = 0
    for k in range(shape.entries):
        name = f'app_{k}'
        folder = root / name
        for file, text in benchgen.generate(shape.lines, k + 1, shape.files).items():
            write(folder / file, text)
            sources += 1
        if k == shape.entries - 1:
            entries.append(folder / 'main.jai')
            continue
        decls, total = generated_code(name, shape.generated)
        write(folder / 'build.jai', BUILD % {'name': name, 'generated': decls})
        write(folder / 'glue.jai', GLUE % {'name': name, 'sum': total})
        sources += 2
        entries.append(folder / 'build.jai')
        if k == 0:
            first_parts = sorted(p for p in folder.glob('part_*.jai'))
    tests: list[Path] = []
    for t in range(shape.tests):
        for file, text in benchgen.generate(shape.test_lines, 100 + t, 1).items():
            path = root / 'tests' / f'test_{t}.jai'
            write(path, text)
            tests.append(path)
            sources += 1
    listed = ', '.join(f'"{p.relative_to(root).as_posix()}"' for p in entries)
    write(root / 'jacket.toml', f'[project]\nentry = [{listed}]\n')
    if first_parts:
        document = first_parts[len(first_parts) // 2]
        small = min(first_parts, key=lambda p: p.stat().st_size)
    else:
        document = small = root / 'app_0' / 'main.jai'
    with document.open('a', encoding='utf-8') as out:
        out.write('\n' + TYPE_ERROR)
    return Project(root, tuple(entries), tuple(tests), document, small, sources)
