#!/usr/bin/env python3
"""Compile all real allocator domains from prepared pinned SDK/owned adapters."""

import argparse
import json
import os
from pathlib import Path
import platform
import subprocess

import sys

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from binding_providers.prepare_rpmalloc import ROOT, prepare
from binding_providers.rpmalloc_profiles import PROFILES, c_definitions


def platform_c_flags(system):
    # Strict C11 suppresses glibc's default POSIX/BSD declaration surface.
    # Define features on the command line, before any producer/SDK header.
    if system == 'Linux':
        return ['-D_DEFAULT_SOURCE=1', '-D_POSIX_C_SOURCE=200809L']
    return []


def build_windows(checked, output, profile, kind, folder, source, api, cc, target):
    """One library of a profile for Windows: `<name>.lib` (static), `<name>.dll` and its import library
    `dynamic-imports/<name>.lib`, all against the static C runtime like the other native libraries.
    A callbacks library links the import library of its SDK library, so the SDK is built first."""
    from native_libs.build_native_libs import windows_exports

    name = profile[kind]
    obj = output/(name+'.obj')
    checked([cc, '--target='+target, '-fms-runtime-lib=static', '-std=c11', '-Wall', '-Wextra', '-Werror', '-O2',
             '-isystem', source, '-I', ROOT/'stdlib/internal/bindings/rpmalloc-heaps',
             *c_definitions(profile, api['functions']), '-c',
             ROOT/'stdlib/internal/bindings'/folder/'bridge.c', '-o', obj])
    (output/(name+'.lib')).unlink(missing_ok=True)
    checked(['llvm-lib', '/nologo', '/out:'+str(output/(name+'.lib')), obj])
    imports = output/'dynamic-imports'
    imports.mkdir(exist_ok=True)
    dependencies = [imports/(profile['sdk']+'.lib')] if kind == 'callbacks' else []
    checked([cc, '--target='+target, '-fms-runtime-lib=static', '-shared', '-o', output/(name+'.dll'), obj,
             *dependencies, '-Wl,/DEF:'+str(windows_exports([obj], output, name)),
             '-Wl,/DEFAULTLIB:libcmt', '-Wl,/IMPLIB:'+str(imports/(name+'.lib'))])
    print('Built '+name+' for '+target, flush=True)


def build(output, architectures=(), selected=None, source=None, sanitize=(), cc=None, target=None):
    output = output.resolve()
    output.mkdir(parents=True, exist_ok=True)
    source = source or prepare(ROOT/'.work/vendor/rpmalloc', output/'rpmalloc-source')
    api = json.loads((ROOT/'stdlib/internal/bindings/rpmalloc-sdk/provenance.json').read_text(encoding='utf-8'))
    checks = []
    system = platform.system()
    cc = cc or os.environ.get('CC') or ('clang' if system == 'Windows' else 'cc')
    if system not in ('Darwin', 'Linux', 'Windows'):
        raise ValueError('Native allocator artifact construction requires macOS, Linux or Windows')
    if system == 'Windows':
        target = target or ('aarch64' if platform.machine().lower() in ('arm64', 'aarch64') else 'x86_64') + '-pc-windows-msvc'

    def checked(command):
        command = [str(x) for x in command]
        process = subprocess.run(command, capture_output=True, text=True, encoding="utf-8")
        checks.append(dict(command=command, exit=process.returncode,
                           stdout=process.stdout, stderr=process.stderr))
        (output/'rpmalloc-build.json').write_text(json.dumps(checks, indent=2)+'\n', encoding='utf-8')
        if process.returncode:
            raise SystemExit(process.stdout + process.stderr)

    sanitizer_flags = ['-fsanitize='+','.join(sanitize)] if sanitize else []
    for profile in PROFILES:
        for kind, folder in [('sdk', 'rpmalloc-heaps'), ('callbacks', 'rpmalloc-callbacks')]:
            if selected is not None and profile[kind] not in selected:
                continue
            if system == 'Windows':
                build_windows(checked, output, profile, kind, folder, source, api, cc, target)
                continue
            archives = []
            shared_libraries = []
            for arch in architectures or [None]:
                name = profile[kind]+('-'+arch if arch else '')
                obj = output/(name+'.o')
                archive = output/(name+'.a')
                commands = [[cc, *platform_c_flags(system), '-std=c11', '-Wall', '-Wextra', '-Werror', '-O2', '-fPIC',
                             *(['-arch', arch] if arch else []), '-isystem', source,
                             '-I', ROOT/'stdlib/internal/bindings/rpmalloc-heaps',
                             *c_definitions(profile, api['functions']), *sanitizer_flags, '-c',
                             ROOT/'stdlib/internal/bindings'/folder/'bridge.c', '-o', obj],
                            ['ar', 'rcs', archive, obj]]
                for command in commands:
                    checked(command)
                archives.append(archive)
                suffix = '.dylib' if system == 'Darwin' else '.so'
                shared = output/(name+suffix)
                filename = 'lib'+profile[kind]+suffix
                dependencies = []
                if kind == 'callbacks':
                    dependencies = ['-L', output, '-l'+profile['sdk']]
                if system == 'Darwin':
                    flags = ['-dynamiclib', '-Wl,-install_name,@rpath/'+filename,
                             '-Wl,-rpath,@loader_path', '-Wl,-headerpad_max_install_names']
                else:
                    flags = ['-shared', '-Wl,-soname,'+filename, '-Wl,-rpath,$ORIGIN',
                             '-pthread', '-lm']
                checked([cc, *(['-arch', arch] if arch else []), *flags, *sanitizer_flags,
                         obj, *dependencies, '-o', shared])
                shared_libraries.append(shared)
            target = output/('lib'+profile[kind]+'.a')
            if len(archives) == 1:
                target.write_bytes(archives[0].read_bytes())
            else:
                checked(['lipo', '-create', *archives, '-output', target])
            print('Built '+str(target), flush=True)
            target = output/('lib'+profile[kind]+suffix)
            if len(shared_libraries) == 1:
                target.write_bytes(shared_libraries[0].read_bytes())
            else:
                checked(['lipo', '-create', *shared_libraries, '-output', target])
            print('Built '+str(target), flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, default=ROOT/'.work/native')
    parser.add_argument('--arch', action='append', choices=('x86_64', 'arm64'), default=[])
    parser.add_argument('--sanitize', action='append', choices=('address', 'undefined'), default=[])
    parser.add_argument('--cc', type=Path, help='Native compiler; use the Jai LLVM toolchain for sanitizer builds')
    args = parser.parse_args()
    if args.arch and platform.system() != 'Darwin':
        parser.error('--arch is supported by the Mac universal build only')
    build(args.output, args.arch, sanitize=args.sanitize, cc=args.cc)


if __name__ == '__main__':
    main()
