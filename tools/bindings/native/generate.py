#!/usr/bin/env python3
"""Generate stdlib binding modules from pinned C headers with Bindings_Generator.

Fetches each module's pinned headers, runs tools/bindings/native/generate.jai on them and formats the result
with jaifmt. A library the release builds is pinned in tools/native/native-libs.json, so its bindings match
the library; system SDK headers are pinned in tools/native_bindings/dependencies.json.
Docs: docs/tools/native-bindings.md.

Usage: PYTHONPATH=tools python3 tools/bindings/native/generate.py [--module M]... [--check]
"""

import argparse
import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from native.build_native_libs import fetch
from toolkit.host import require_tool
from toolkit.platforms import MINGW_PREFIXES
from toolkit.repo import ROOT, cargo_binary, jaifmt_path, stdlib_env

NATIVE_LIBS = 'tools/native/native-libs.json'
SDK_HEADERS = 'tools/native_bindings/dependencies.json'
CACHE = ROOT / '.work/bindings'
DRIVER = Path(__file__).with_name('generate.jai')

# Each generated module and the pins its headers come from, as (manifest, pin). The headers, defines and
# libraries of a module are in generate.jai, which names a header by its pin: `lz4/lib/lz4.h`.
MODULES = {
    'lz4': [(NATIVE_LIBS, 'lz4')],
    'xxHash': [(NATIVE_LIBS, 'xxhash070')],
    'stb_image': [(NATIVE_LIBS, 'stb')],
    'stb_image_resize': [(NATIVE_LIBS, 'stb')],
    'stb_image_write': [(NATIVE_LIBS, 'stb')],
    'stb_vorbis': [(NATIVE_LIBS, 'stb')],
    'meshoptimizer': [(NATIVE_LIBS, 'meshoptimizer')],
    'MojoShader': [(NATIVE_LIBS, 'mojoshader')],
    'freetype': [(NATIVE_LIBS, 'freetype')],
    'dxgi': [(SDK_HEADERS, 'mingw_w64')],
    'd3d_compiler': [(SDK_HEADERS, 'mingw_w64')],
    'd3d11': [(SDK_HEADERS, 'mingw_w64')],
    'd3d12': [(SDK_HEADERS, 'mingw_w64')],
    'SDL': [(SDK_HEADERS, 'sdl2-runtime-headers')],
    'X11': [(SDK_HEADERS, 'x11'), (SDK_HEADERS, 'xorgproto'), (SDK_HEADERS, 'libglvnd'), (SDK_HEADERS, 'opengl_registry'), (SDK_HEADERS, 'egl_registry')],
    'Vulkan': [(SDK_HEADERS, 'vulkan_headers')],
    'Curl': [(SDK_HEADERS, 'curl')],
}

# Modules whose types differ on Windows, where `long` is 32 bits. They also get `declarations/windows.jai`,
# generated against the MinGW-w64 C library headers, which lay types out as MSVC does.
WINDOWS = {'freetype', 'Vulkan', 'Curl'}

# Modules that exist only on Windows: one `declarations.jai`, generated against the MinGW-w64 headers.
WINDOWS_ONLY = {'dxgi', 'd3d_compiler', 'd3d11', 'd3d12'}


def pins_of(manifest):
    data = json.loads((ROOT / manifest).read_text())
    return data['sources'] if manifest == NATIVE_LIBS else data


def header_comment(sources):
    names = ', '.join(f'{source["repository"]} {source["revision"]}' for _, source in sources)
    manifests = ' and '.join(sorted({manifest for manifest, _ in sources}))
    return (f'// From the headers of {names}, pinned in {manifests}.\n'
            '// Regenerate with tools/bindings/native/generate.py; do not edit.\n')


def require(path, hint):
    if not path.is_file():
        sys.exit(f'{path} does not exist; {hint}')
    return path


def windows_arguments(target='x86_64-w64-mingw32'):
    """The clang arguments that parse headers for x64 Windows: its target and the MinGW-w64 C headers."""
    gcc = require_tool(MINGW_PREFIXES['windows-x64-mingw'] + '-gcc',
                       'install MinGW-w64 (brew install mingw-w64, or apt install gcc-mingw-w64-x86-64)')
    listing = subprocess.run([gcc, '-xc', '-E', '-v', '-'], input='', capture_output=True, text=True,
                             check=True).stderr
    folders = listing.split('#include <...> search starts here:\n', 1)[1].split('End of search list.', 1)[0].split()
    # GCC's own folders hold its compiler headers; clang brings its own.
    folders = [folder for folder in folders if '/lib/gcc/' not in folder or folder.endswith('-mingw32/include')]
    return [f'--target={target}', '-nostdlibinc', *(f'-isystem{folder}' for folder in folders)]


def com_identifiers(text, include):
    """The identifier of each COM interface in `text`, as a constant named `<interface>_UUID`.

    The headers give an interface its identifier in `__CRT_UUID_DECL`, which the generator cannot read; the
    `IID_` objects they declare are in a static library, not in the DLL.
    """
    declared = re.compile(r'^__CRT_UUID_DECL\((\w+),\s*(0x\w+),\s*(0x\w+),\s*(0x\w+),([^)]*)\)', re.M)
    found = {}
    for header in sorted(include.glob('*.h')):
        for name, a, b, c, rest in declared.findall(header.read_text(errors='replace')):
            tail = [int(part, 16) for part in rest.replace('\n', ' ').split(',')]
            found[name] = (f'{int(a, 16):08x}-{int(b, 16):04x}-{int(c, 16):04x}-{tail[0]:02x}{tail[1]:02x}-'
                           + ''.join(f'{byte:02x}' for byte in tail[2:]))
    lines = [f'{name}_UUID :: "{found[name]}";' for name in re.findall(r'^(I\w+) :: struct', text, re.M) if name in found]
    return '\n' + '\n'.join(lines) + '\n' if lines else ''


def driver(jaic, scratch, system):
    """The generator built for `system`, which the interpreter would run far too slowly on a large header."""
    exe = scratch / ('generate-' + system.replace('.', '-'))
    if not exe.exists():
        done = subprocess.run([str(jaic), str(DRIVER), '-o', '-exe', str(exe), '-add', f'BINDINGS_OS :: {system};'],
                              cwd=ROOT, env=stdlib_env(), capture_output=True, text=True)
        if done.returncode != 0:
            sys.exit(f'generator build failed\n{done.stdout}{done.stderr}')
    return exe


def generate(module, jaic, jaifmt, scratch, system, clang_arguments):
    sources, folders = [], []
    for manifest, pin in MODULES[module]:
        source = pins_of(manifest)[pin]
        sources.append((manifest, source))
        folders.append(f'{pin}={fetch(source, CACHE / pin)}')
    header = scratch / (module + '.header')
    header.write_text(header_comment(sources))
    raw = scratch / (module + '.jai')
    extra = ['--', *clang_arguments] if clang_arguments else []
    done = subprocess.run([str(driver(jaic, scratch, system)), module, str(raw), str(header), *folders, *extra],
                          cwd=ROOT, env=stdlib_env(), capture_output=True, text=True)
    if done.returncode != 0:
        sys.exit(f'{module}: generation failed\n{done.stdout}{done.stderr}')
    text = raw.read_text()
    if module in WINDOWS_ONLY:
        text += '\n#scope_export\n' + com_identifiers(text, Path(folders[0].split('=', 1)[1]) / 'mingw-w64-headers/include')
    formatted = subprocess.run([str(jaifmt), '--stdin', '--config', str(ROOT / 'jacket.toml')],
                               input=text, capture_output=True, text=True, check=True)
    return formatted.stdout


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--module', action='append', choices=sorted(MODULES))
    parser.add_argument('--check', action='store_true', help='exit 1 when a committed file differs')
    parser.add_argument('--jaic', type=Path, help='jaic to run the generator with (default: the release build)')
    parser.add_argument('--formatter', type=Path, help="jaifmt to format with (default: the checkout's own)")
    args = parser.parse_args()
    jaic = require(args.jaic or cargo_binary('jaic', 'release'), 'build it with `just build --release`')
    jaifmt = require(args.formatter or jaifmt_path(), 'build it with `just fmt`')
    stale = []
    modules = args.module or list(MODULES)
    windows = windows_arguments() if (WINDOWS | WINDOWS_ONLY).intersection(modules) else []
    with tempfile.TemporaryDirectory() as scratch:
        for module in modules:
            # Each declarations file, the system it is for and its extra clang arguments. The host's
            # headers stand for every system but Windows: they agree on the sizes of C's types.
            outputs = [('declarations.jai', 'OS', [])]
            if module in WINDOWS_ONLY:
                outputs = [('declarations.jai', 'Operating_System_Tag.WINDOWS', windows)]
            if module in WINDOWS:
                outputs.append(('declarations/windows.jai', 'Operating_System_Tag.WINDOWS', windows))
            for name, system, clang_arguments in outputs:
                text = generate(module, jaic, jaifmt, Path(scratch), system, clang_arguments)
                out = ROOT / 'stdlib' / module / name
                if args.check:
                    if not out.is_file() or out.read_text() != text:
                        stale.append(str(out.relative_to(ROOT)))
                else:
                    out.parent.mkdir(exist_ok=True)
                    out.write_text(text)
                    print('wrote ' + str(out.relative_to(ROOT)))
    if stale:
        sys.exit('Stale generated bindings:\n' + '\n'.join(stale))


if __name__ == '__main__':
    main()
