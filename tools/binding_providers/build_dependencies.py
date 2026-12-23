#!/usr/bin/env python3
"""Fetch hash-pinned official native C sources and build real host libraries.

All downloads and outputs stay inside this clean-room workspace. No Git access,
credentials, compiler binaries, or Jai compiler sources are involved.
"""

import argparse
import os
from pathlib import Path
import platform
import shutil
import urllib.request  # noqa: F401  (the tests patch urlopen through this module)
import sys

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.download import fetch, pinned_archive
from binding_providers.sdl_sdk_headers import prepare_runtime_headers
from binding_providers.config import RPMALLOC_SDK_BUILD_OPTIONS
from binding_providers.prepare_rpmalloc import prepare as prepare_rpmalloc
from binding_providers.rpmalloc_profiles import PROFILES
from binding_providers.build_rpmalloc import build as build_rpmalloc
from toolkit.hashing import sha256_bytes, sha256_file
from toolkit.process import run
from toolkit.repo import ROOT
from toolkit.upstream import Manifest


INPUTS = {
    'lz4': {'lz4'}, 'xxhash070': {'xxhash070'}, 'meshoptimizer': {'meshoptimizer'},
    'graphics_macro_probe': set(),
    'sdl_abi_probe': {'sdl2-headers'}, 'imgui': {'imgui'},
    'sdl_runtime_abi_probe': {'sdl2-runtime-headers'},
    'stb_image': {'stb'}, 'stb_image_resize': {'stb'},
    'stb_image_write': {'stb'}, 'stb_vorbis': {'stb'}, 'mojoshader': {'mojoshader'},
    'binding_rpmalloc_sdk': {'rpmalloc'}, 'rpmalloc_sdk_probe': {'rpmalloc'},
    'binding_rpmalloc_sdk_nostats': {'rpmalloc'},
    'binding_callback_context': set(),
    'binding_rpmalloc_callbacks': {'rpmalloc'},
    'binding_rpmalloc_callbacks_nostats': {'rpmalloc'},
    'rpmalloc_callback_probe': {'rpmalloc'}, 'rpmalloc_storage_probe': {'rpmalloc'},
    'fsevents_context_probe': set(),
    'posix_abi_probe': set(), 'posix_stream_probe': set(), 'imgui_abi_probe': {'imgui'},
}

LIBRARY_DEPENDENCIES = {
    'binding_rpmalloc_callbacks': {'binding_rpmalloc_sdk'},
    'binding_rpmalloc_callbacks_nostats': {'binding_rpmalloc_sdk_nostats'},
    'rpmalloc_callback_probe': {'binding_rpmalloc_sdk'},
}
for profile in PROFILES:
    INPUTS[profile['sdk']] = {'rpmalloc'}
    INPUTS[profile['callbacks']] = {'rpmalloc'}
    LIBRARY_DEPENDENCIES[profile['callbacks']] = {profile['sdk']}


def library_closure(selected):
    selected = set(selected)
    pending = list(selected)
    while pending:
        for dependency in LIBRARY_DEPENDENCIES.get(pending.pop(), ()):
            if dependency not in selected:
                selected.add(dependency)
                pending.append(dependency)
    return selected


def download(url, attempts=4):
    """Fetch a pinned archive; hosted runners drop connections now and then, so retry with backoff."""
    return fetch(url, timeout=60, attempts=max(attempts, 6))


def prepare_source(name, source, vendor):
    """Validate a pinned release before using its files; otherwise use pinned raw inputs."""
    archive_root = None
    if 'archive' in source:
        pin = source['archive']
        archive_root = vendor / pin['root']
        # The tree is recreated whole from the verified archive each time: checking only the listed
        # primary headers would leave cached transitive headers and sources mutable.
        pinned_archive(pin['url'], pin['sha256'], pin['root'], archive_root,
                       cache=vendor / (name + '.tar.gz'), timeout=60)
    for filename, expected in source.get('files', {}).items():
        path = vendor / name / filename
        if not path.exists():
            if archive_root is not None:
                data = (archive_root / filename).read_bytes()
            else:
                url = 'https://raw.githubusercontent.com/' + source['repository'] + '/' + source['revision'] + '/' + filename
                data = download(url)
            if sha256_bytes(data) != expected:
                raise RuntimeError('Native source hash mismatch: ' + name + '/' + filename)
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
        if sha256_file(path) != expected:
            raise RuntimeError('Native source hash mismatch: ' + str(path))


def write_stb_units(objects):
    """Write the stb_image, stb_image_resize and stb_image_write sources, returning them by library name.

    The sources come from the shared native manifest, so every builder of these libraries exports the same
    symbols (stb_image_write carries the `jai_stbiw_free` the Deflate cross-check test links).
    """
    libraries = Manifest().libraries()
    units = {}
    for name in ('stb_image', 'stb_image_resize', 'stb_image_write'):
        path = objects / (name + '.c')
        path.write_text(libraries[name]['code'], encoding='utf-8')
        units[name] = [path]
    return units


def write_meshoptimizer_support(objects):
    """Write the unit of the shared native manifest that serves meshoptimizer's `operator new` from the C heap."""
    path = objects / 'meshoptimizer_support.cpp'
    path.write_text(Manifest().libraries()['meshoptimizer']['support'], encoding='utf-8')
    return path


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, default=ROOT / '.work/native')
    parser.add_argument('--library', action='append', choices=sorted(INPUTS),
                        help='Build only selected real native libraries and their pinned inputs')
    args = parser.parse_args()
    vendor = ROOT / '.work/vendor'
    manifest = Manifest().pins()
    selected = library_closure(args.library or INPUTS)
    # The default builds every library and so validates every pin they read. A scoped build records only
    # its actual dependency closure; it is not evidence for the other SDK pins.
    dependencies = set().union(*(INPUTS[name] for name in selected))
    for name in sorted(dependencies):
        prepare_source(name, manifest[name], vendor)
    args.output.mkdir(parents=True, exist_ok=True)
    rpmalloc_source = (prepare_rpmalloc(vendor/'rpmalloc', args.output/'rpmalloc-source')
                       if 'rpmalloc' in dependencies else None)
    if rpmalloc_source is not None:
        build_rpmalloc(args.output, selected=selected, source=rpmalloc_source)
    if platform.system() == 'Darwin':
        apple_object = args.output/'apple_abi_probe.o'
        run(['cc','-Wall','-Wextra','-Werror','-c',ROOT/'stdlib/Bindings_Generator/tests/driven/sdk/apple_abi_probe.m',
             '-o',apple_object])
        run(['ar','rcs',args.output/'libapple_abi_probe.a',apple_object])
        run(['cc','-dynamiclib',ROOT/'stdlib/Bindings_Generator/tests/driven/sdk/apple_abi_probe.m',
             '-framework','Foundation','-framework','Metal',
             '-o',args.output/'libapple_abi_probe.dylib'])
        # What the AppKit and Metal tests ask Apple's own frameworks through.
        for name in ('appkit_probe', 'appkit_ui_probe', 'appkit_receiver_probe', 'appkit_backing_scale_probe',
                     'appkit_metal_contract_probe', 'metal_attachment_probe', 'metal_resource_probe'):
            source = ROOT/f'stdlib/Bindings_Generator/tests/driven/sdk/{name}.m'
            # An executable links a named library from its archive; compile-time runs load the dylib.
            # With modules the object names its frameworks, so a program that links the archive gets them.
            run(['cc','-fmodules','-c',source,'-o',args.output/f'{name}.o'])
            run(['ar','rcs',args.output/f'lib{name}.a',args.output/f'{name}.o'])
            run(['cc','-dynamiclib',source,
                 '-framework','AppKit','-framework','Metal','-framework','QuartzCore',
                 '-o',args.output/f'lib{name}.dylib'])
    runtime_sdl_headers = (prepare_runtime_headers(
        vendor/manifest['sdl2-runtime-headers']['archive']['root'],
        args.output/'sdl2-runtime-headers')
        if 'sdl_runtime_abi_probe' in selected else [])
    objects = args.output / 'objects'
    objects.mkdir(exist_ok=True)
    units = {
        'lz4': [vendor/'lz4/lib/lz4.c', vendor/'lz4/lib/lz4hc.c'],
        'xxhash070': [vendor/'xxhash070/xxhash.c'],
        'meshoptimizer': [*sorted((vendor/'meshoptimizer/src').glob('*.cpp')), write_meshoptimizer_support(objects)],
        'binding_callback_context': [ROOT/'stdlib/internal/bindings/callback-context/bridge.c'],
        'graphics_macro_probe': [ROOT/'stdlib/Bindings_Generator/tests/driven/sdk/generated/d3d12_macro_probe.c'],
        'sdl_abi_probe': [ROOT/'stdlib/Bindings_Generator/tests/driven/sdk/sdl_abi_probe.c'],
        'sdl_runtime_abi_probe': [ROOT/'stdlib/Bindings_Generator/tests/driven/sdk/sdl_runtime_abi_probe.c'],
        'posix_abi_probe': [ROOT/'stdlib/Bindings_Generator/tests/driven/sdk/posix_abi_probe.c'],
        'posix_stream_probe': [ROOT/'stdlib/Bindings_Generator/tests/driven/sdk/posix_stream_probe.c'],
        'rpmalloc_sdk_probe': [ROOT/'stdlib/Bindings_Generator/tests/driven/sdk/generated/rpmalloc_sdk_probe.c'],
        'rpmalloc_callback_probe': [ROOT/'stdlib/Bindings_Generator/tests/driven/sdk/rpmalloc_callback_probe.c',
                                   ROOT/'stdlib/Bindings_Generator/tests/driven/sdk/rpmalloc_sdk_config_probe.c'],
        'rpmalloc_storage_probe': [ROOT/'stdlib/Bindings_Generator/tests/driven/sdk/generated/rpmalloc_storage_probe.c'],
        'imgui_abi_probe': [ROOT/'stdlib/Bindings_Generator/tests/driven/sdk/imgui_abi_probe.cpp'],
        'imgui': [vendor/manifest['imgui']['archive']['root']/name for name in
                  ('imgui.cpp','imgui_draw.cpp','imgui_tables.cpp','imgui_widgets.cpp','imgui_demo.cpp')],
    }
    if platform.system() == 'Darwin':
        units['fsevents_context_probe'] = [ROOT/'stdlib/Bindings_Generator/tests/driven/sdk/fsevents_context_probe.c']
    units.update(write_stb_units(objects))
    units['stb_vorbis'] = [vendor/'stb/stb_vorbis.c']
    for name, sources in units.items():
        if name not in selected:
            continue
        compiled = []
        for i, path in enumerate(sources):
            obj = objects / (name + str(i) + '.o')
            includes = ['-isystem',vendor/manifest['sdl2-headers']['archive']['root']/'include'] if name=='sdl_abi_probe' else []
            if name == 'sdl_runtime_abi_probe':
                includes = [flag for root in runtime_sdl_headers for flag in ('-isystem', root)]
            if name == 'imgui_abi_probe':
                includes = ['-isystem',vendor/manifest['imgui']['archive']['root']]
            if name.startswith('binding_rpmalloc_') or name in ('rpmalloc_sdk_probe', 'rpmalloc_callback_probe', 'rpmalloc_storage_probe'):
                includes = ['-isystem', rpmalloc_source]
                includes += ['-D'+option+'='+str(value) for option,value in RPMALLOC_SDK_BUILD_OPTIONS.items()]
            # As the release builds it, so linking it takes no C++ runtime library.
            flags = ['-fno-exceptions', '-fno-rtti', '-fno-threadsafe-statics'] if name == 'meshoptimizer' else []
            run(['c++' if path.suffix == '.cpp' else 'cc', '-O2', '-fPIC', *flags, '-I', vendor/'stb', *includes, '-c', path, '-o', obj])
            compiled.append(obj)
        run(['ar', 'rcs', args.output / ('lib' + name + '.a'), *compiled])
        suffix = '.dylib' if platform.system() == 'Darwin' else '.so'
        extra = []
        if name == 'fsevents_context_probe':
            extra = ['-framework', 'CoreServices']
        if name == 'rpmalloc_callback_probe':
            # Shared adapters must use the same SDK instance as allocations.
            # Statically embedding a second allocator would split ownership.
            # The SDK sits next to the probe: the interpreter dlopens the probe on its own, so the
            # loader needs the probe's directory in its search path to find the SDK.
            extra = ['-L', args.output, '-lbinding_rpmalloc_sdk'+('_nostats' if name.endswith('_nostats') else ''),
                     '-Wl,-rpath,@loader_path' if suffix == '.dylib' else '-Wl,-rpath,$ORIGIN']
        run(['c++' if name == 'imgui' else 'cc', '-dynamiclib' if suffix == '.dylib' else '-shared', *compiled,
             '-lm', *extra, '-o', args.output / ('lib' + name + suffix)])
        print('Built ' + name)
    if 'mojoshader' not in selected:
        return
    mojo = vendor/manifest['mojoshader']['archive']['root']
    # MojoShader's CMake asks the version control tool for the changeset, and the pinned archive is
    # unpacked inside this repository, so it would report this checkout's history (or "???" for a
    # shallow clone). Name the pinned revision instead.
    changeset = 'git-' + manifest['mojoshader']['revision'][:8]
    identity = f'-DMOJOSHADER_NO_VERSION_INCLUDE -DMOJOSHADER_CHANGESET=\\"{changeset}\\"'
    # CMake still writes that answer into the tree's own mojoshader_version.h, which the probes
    # include: git stops at the vendor folder, so it is "???", not this checkout's commits (two
    # lines when HEAD is a merge, which no longer compiles).
    configure_env = {**os.environ, 'GIT_CEILING_DIRECTORIES': str(Path(mojo).resolve().parent)}
    for shared in (False, True):
        build = args.output/('mojoshader-shared' if shared else 'mojoshader-static')
        run(['cmake','-S',mojo,'-B',build,'-DCMAKE_BUILD_TYPE=Release',
             '-DCMAKE_POLICY_VERSION_MINIMUM=3.5','-DCMAKE_C_FLAGS='+identity,'-DEFFECT_SUPPORT=ON',
             '-DBUILD_SHARED_LIBS='+('ON' if shared else 'OFF')], env=configure_env)
        run(['cmake','--build',build,'--target','mojoshader','--parallel','4'])
        suffix = ('.dylib' if platform.system()=='Darwin' else '.so') if shared else '.a'
        shutil.copy2(build/('libmojoshader'+suffix),args.output/('libmojoshader'+suffix))


if __name__ == '__main__':
    main()
