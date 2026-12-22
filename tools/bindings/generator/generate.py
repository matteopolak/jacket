#!/usr/bin/env python3
"""Generate stdlib binding modules from pinned C headers with Bindings_Generator.

Fetches each module's pinned headers, runs tools/bindings/generator/generate.jai on them and formats the result
with jaifmt. Every source is pinned in tools/bindings/sources.json, which also holds the libraries the release builds,
so their bindings match the library.
Docs: docs/maintainers/tools/native-bindings.md.

Usage: python3 tools/bindings/generator/generate.py [--module M]... [--check]
"""

import argparse
import concurrent.futures
import difflib
import hashlib
import io
import json
import os
import shutil
import tarfile
import zipfile
import re
import subprocess
import sys
import tempfile
from pathlib import Path

import function_macros
import member_aliases
import notes
import part_imports
sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
import windows_imports
import gl_procedures
import libclang_stage
import merge_systems
from bindings import sdl3_notices
import winmd
import windows_members
import windows_parameters
import windows_types
from binding_providers import rpmalloc_profiles
from native_libs.build_native_libs import fetch
from toolkit.download import pinned
from toolkit import llvm
from toolkit.host import require_tool
from toolkit import xcode
from toolkit.platforms import MINGW_PREFIXES
from toolkit.repo import ROOT, cargo_binary, jaifmt_path, stdlib_env
from toolkit.upstream import Manifest, MANIFEST as SOURCES

MANIFEST = Manifest()
CACHE = ROOT / '.work/bindings'
DRIVER = Path(__file__).with_name('generate.jai')


def macos_target(cpu='arm64'):
    """The clang target for macOS at the deployment minimum `host.macos_sdk` of the manifest pins. Without a version
    clang takes the one of the system it runs on, which `__MAC_OS_X_VERSION_MIN_REQUIRED` then repeats in the output.

    >>> macos_target('x86_64')
    '--target=x86_64-apple-macos15.5'
    """
    return f'--target={cpu}-apple-macos{MANIFEST.host("macos_sdk")["minimum_version"]}'


def ios_target(cpu='arm64', simulator=False):
    """The clang target for iOS at the deployment minimum `host.ios_sdk` of the manifest pins, for the simulator when asked.

    >>> ios_target()
    '--target=arm64-apple-ios18.5'
    >>> ios_target('x86_64', simulator=True)
    '--target=x86_64-apple-ios18.5-simulator'
    """
    return f'--target={cpu}-apple-ios{MANIFEST.host("ios_sdk")["minimum_version"]}' + ('-simulator' if simulator else '')


# Each generated module and the sources its headers come from, named as in tools/bindings/sources.json. The
# headers, defines and libraries of a module are in generate.jai, which names a header by its pin: `lz4/lib/lz4.h`.
MODULES = {
    'rpmalloc': ['rpmalloc'],
    'lz4': ['lz4', 'debian_sysroot'],
    'xxHash': ['xxhash070'],
    'mbedtls': ['mbedtls'],
    'stb_image': ['stb', 'debian_sysroot'],
    'stb_image_resize': ['stb'],
    'stb_image_write': ['stb'],
    'stb_vorbis': ['stb', 'debian_sysroot'],
    'pl_mpeg': ['pl_mpeg', 'debian_sysroot'],
    'meshoptimizer': ['meshoptimizer', 'debian_sysroot'],
    'MojoShader': ['mojoshader', 'debian_sysroot'],
    'freetype': ['freetype', 'debian_sysroot'],
    'harfbuzz': ['harfbuzz'],
    'DirectSound': ['mingw_w64'],
    'dxgi': ['mingw_w64'],
    'd3d_common': ['mingw_w64'],
    'd3d11_shader': ['mingw_w64'],
    'd3d12_shader': ['mingw_w64'],
    'd3d_compiler': ['mingw_w64'],
    'd3d11': ['mingw_w64'],
    'd3d12': ['mingw_w64'],
    'SDL': ['sdl2-runtime-headers', 'debian_sysroot'],
    'SDL_syswm': ['sdl2-runtime-headers', 'x11', 'xorgproto',
                  'mingw_w64', 'debian_sysroot'],
    'X11': ['x11', 'xorgproto', 'libglvnd', 'opengl_registry', 'egl_registry', 'debian_sysroot'],
    'macOS': [],
    'Metal': [],
    'ObjC_Runtime': [],
    'Cocoa': [],
    'IOS_Symbols': [],
    'Os_Log': [],
    'Foundation_Symbols': [],
    'POSIX_macos': [],
    'POSIX_ios': [],
    'POSIX_linux': ['debian_sysroot'],
    'POSIX_android': ['android_ndk'],
    'Linux': ['debian_sysroot'],
    'dxc_compiler': ['dxc-sdk', 'mingw_w64'],
    'evdev': ['libevdev', 'debian_sysroot'],
    'Android': ['android_ndk'],
    'Android_AAudio': ['android_ndk'],
    'Android_EGL': ['android_ndk'],
    'Android_GLES': ['android_ndk'],
    'Android_Netdb': ['android_ndk'],
    'Android_Random': ['android_ndk'],
    'Wasm_Host': ['jai_wasm_host'],
    'Libc_linux': ['debian_sysroot'],
    'Libc_android': ['android_ndk'],
    'Libc_android_log': ['android_ndk'],
    'Libc_macos': [],
    'Libc_ios': [],
    'Libc_windows': ['mingw_w64'],
    'Libc_wasm': ['wasi_sysroot'],
    'Io_Uring': ['linux_io_uring', 'debian_sysroot'],
    'GL_Stdio_linux': ['debian_sysroot'],
    'GL_Stdio_macos': [],
    'GL_Stdio_windows': ['mingw_w64'],
    'WASI_Libc': ['wasi_sysroot'],
    'WASI_Socket_Libc': ['wasi_sysroot'],
    'Vulkan': ['vulkan_headers', 'debian_sysroot'],
    'Windows': ['mingw_w64', 'win32metadata'],
    'GL': ['libglvnd', 'opengl_registry', 'egl_registry'],
    'GL_WGL': ['mingw_w64', 'opengl_registry', 'egl_registry'],
    'GL_GLX': ['libglvnd', 'opengl_registry', 'egl_registry',
               'x11', 'xorgproto'],
    'nvidia_aftermath': ['nsight_aftermath', 'mingw_w64', 'vulkan_headers', 'debian_sysroot'],
    'Curl': ['curl', 'debian_sysroot'],
    'ImGui': ['imgui', 'debian_sysroot'],
    'Raylib': ['raylib'],
    'mimalloc': ['mimalloc'],
    'rpmalloc2': ['rpmalloc2'],
    'SDL3': ['sdl3'],
    'WebGPU': ['webgpu_headers'],
    # Our own C libraries: the header beside the source (a library of sources.json, not a source).
    'Audio_Output': ['jai_audio_output'],
    'Portable_Watch': ['portable_watch'],
    'Callback_Context': ['binding_callback_context'],
    'Debug_Native': ['developer_debug'],
    'Check_Native': ['developer_check'],
    'Clipboard_X11': ['portable_clipboard'],
    'Crash_Posix': ['crash_native'],
    'Crash_Windows': ['crash_native'],
    'C_Runtime_Windows': ['mingw_w64'],
    'Winsock': ['mingw_w64'],
    'Generator_Platform': ['developer_tools'],
}

# Modules written below another folder of the stdlib than their own name.
FOLDERS = {'Raylib': 'Extensions/Raylib', 'mimalloc': 'internal/bindings/mimalloc', 'rpmalloc2': 'internal/bindings/rpmalloc2', 'SDL3': 'Extensions/SDL3', 'WebGPU': 'Extensions/WebGPU',
           'Audio_Output': 'internal/bindings/audio-output', 'Portable_Watch': 'internal/bindings/portable-watch', 'Callback_Context': 'internal/bindings/callback-context',
           'Debug_Native': 'internal/bindings/debug-native', 'Check_Native': 'internal/bindings/check-native',
           'Clipboard_X11': 'internal/bindings/clipboard-x11', 'Crash_Posix': 'internal/bindings/crash-posix',
           'Crash_Windows': 'internal/bindings/crash-windows', 'C_Runtime_Windows': 'internal/bindings/c-runtime-windows', 'Winsock': 'internal/bindings/winsock',
           'Generator_Platform': 'internal/bindings/generator-platform', 'WASI_Libc': 'internal/files/wasi-libc',
           'WASI_Socket_Libc': 'internal/net', 'Io_Uring': 'Extensions/Io_Uring',
           'DirectSound': 'internal/bindings/directsound',
           'Wasm_Host': 'internal/bindings/wasm-host'}

# The clang arguments that read SDL_syswm.h for the Mac.
SYSWM_MACOS_ARGUMENTS = [macos_target(), '-DSDL_VIDEO_DRIVER_COCOA']

# The POSIX declarations are written as parts (the `POSIX_PARTS` groups of generate.jai), each a module of its own below
# `internal/bindings/posix`, per system: `<part>/declarations/<system>-<cpu>.jai` with the parts it names imported, and
# `<part>/declarations/<system>.jai`, which loads the file of the target. `PARALLEL` generator runs go side by side.
PARTED = {'POSIX_macos': 'macos', 'POSIX_ios': 'ios', 'POSIX_linux': 'linux', 'POSIX_android': 'android', 'Windows': 'windows'}
PARTS_FOLDER = 'internal/bindings/posix'
# `Windows` is written as parts too, below its own folder and imported under names of its own.
PART_FOLDERS = {'Windows': ('internal/bindings/windows-api', 'Windows_Api')}
PARALLEL = 3

# The condition that selects a CPU's file: the compiler constant that tells it apart.
CPU_CONDITIONS = {'x64': 'CPU == .X64', 'arm64': 'CPU == .ARM64', 'x86': 'ARCHITECTURE == .X86',
                  'arm': 'ARCHITECTURE == .ARM', 'powerpc64': 'ARCHITECTURE == .POWERPC64',
                  's390x': 'ARCHITECTURE == .S390X', 'wasm32': 'ARCHITECTURE == .WASM32',
                  'wasm64': 'ARCHITECTURE == .WASM64'}

# Small parts read from each system's own headers, one module per system, as {module: (folder, system)}: the C library
# calls of `internal/libc`, and the stdio calls of `GL`. Each is written to `<folder>/declarations/<system>.jai`.
SYSTEM_PARTS = {
    **{module: ('internal/bindings/libc-core', system)
       for module, system in (('Libc_linux', 'linux'), ('Libc_android', 'android'), ('Libc_android_log', 'android-log'),
                              ('Libc_macos', 'macos'), ('Libc_ios', 'ios'), ('Libc_windows', 'windows'), ('Libc_wasm', 'wasm'))},
    **{f'GL_Stdio_{system}': ('internal/bindings/gl-stdio', system) for system in ('linux', 'macos', 'windows')},
}

# Modules read once for each CPU, written as one file with each difference in an `#if CPU` block, so what the CPUs
# share is stored once (`merge_systems.fold`): `declarations/linux-x64.jai`, `-arm64.jai` and the rest of X11 become
# `declarations/linux.jai`. A module that is read for a CPU and has no difference gets the text itself.
# Bindings of C libraries whose records follow the width of a pointer or of `size_t`. Each is read for the host (`declarations.jai`),
# for every Linux CPU (`declarations/linux.jai`) and for WebAssembly's memory (`declarations/wasm.jai`), so the 32-bit
# targets have layouts of their own.
LAYOUT_MODULES = {'lz4', 'stb_vorbis', 'pl_mpeg', 'meshoptimizer', 'MojoShader', 'SDL'}

# SDL_config.h would include the configure script's output, which a header pin lacks: the C library headers `SDL_stdinc.h`
# needs are named here instead. SDL has no WebAssembly build.
SDL_LINUX_DEFINES = ['-DSDL_config_h_', '-DHAVE_STDINT_H=1', '-DHAVE_STDLIB_H=1', '-DHAVE_STDIO_H=1', '-DHAVE_STRING_H=1']

CPU_MERGED = {'X11', 'Windows', 'Curl', 'freetype', 'harfbuzz', 'stb_image', 'POSIX_macos', 'POSIX_ios', 'POSIX_linux', 'POSIX_android', 'WebGPU', 'ObjC_Runtime', 'SDL_syswm', 'WASI_Libc', 'WASI_Socket_Libc', *SYSTEM_PARTS, *LAYOUT_MODULES}
CPU_ORDER = ['x64', 'arm64', 'x86', 'arm', 'powerpc64', 's390x', 'wasm32', 'wasm64']
CPU_FILE = re.compile(r'^(?P<stem>.+)-(?P<cpu>x64|arm64|x86|arm|powerpc64|s390x|wasm32|wasm64)(?P<group>-[a-z0-9_]+)?\.jai$')

# Modules read for Windows, for each Linux CPU and for the host, written as one file: what every reading declares alike
# once, and each difference in an `#if` block. The files that start with the name here are the Windows reading of the
# file named without it, and `declarations/linux-<cpu>` is a Linux CPU's.
OS_MERGED = {name: 'declarations/windows' for name in ('Vulkan', 'ImGui', 'nvidia_aftermath')}
OS_ORDER = ['windows', *(f'linux-{cpu}' for cpu in CPU_ORDER), 'other']
OS_CONDITIONS = {'windows': 'OS == .WINDOWS', 'other': '(OS != .WINDOWS && OS != .LINUX)',
                 **{f'linux-{cpu}': f'(OS == .LINUX && {condition})' for cpu, condition in CPU_CONDITIONS.items()}}


def io_uring_enums(text):
    """`text` with io_uring.h's unnamed enums as constants, as C programs use them, and `io_uring_op` a byte wide, as
    the `opcode` of a submission entry holds it."""
    def constants(match):
        lines = []
        for line in match.group(1).splitlines():
            value = re.fullmatch(r'    (\w+) :: cast\(u32\) \((\w+)\);', line)
            if value:
                name, number = value.groups()
                # A value written without its prefix is followed by the C name, which is the one to keep.
                lines.append((name, number))
            elif alias := re.fullmatch(r'    (\w+) :: (\w+);', line):
                lines[lines.index(next(v for v in lines if v[0] == alias.group(2)))] = (alias.group(1), number)
            elif line.strip():
                lines.append(line[4:])
        return ''.join(f'{v}\n' if isinstance(v, str) else f'{v[0]} :: {v[1]};\n' for v in lines)

    text, count = re.subn(r'^(?:anon_enum(?:_\d+)?|IORING_REGISTER) :: enum u32 \{\n(.*?)^\}\n', constants, text,
                          flags=re.M | re.S)
    if count != 4:
        sys.exit(f'io_uring.h: expected 4 unnamed enums, found {count}; update io_uring_enums')

    def narrow(match):
        return match.group(0).replace('enum u32', 'enum u8', 1).replace('cast(u32)', 'cast(u8)')

    text, count = re.subn(r'^io_uring_op :: enum u32 \{\n.*?^\}\n', narrow, text, flags=re.M | re.S)
    if count != 1:
        sys.exit('io_uring.h: `enum io_uring_op` is gone; update io_uring_enums')
    return text


# The parameter names `IDirectSoundBuffer8Vtable` has always had, as {method: {header name: public name}}.
DIRECTSOUND_BUFFER_PARAMETERS = {
    'GetCaps': {'lpDSBufferCaps': 'caps'},
    'GetCurrentPosition': {'lpdwCurrentPlayCursor': 'pdwCurrentPlayCursor', 'lpdwCurrentWriteCursor': 'pdwCurrentWriteCursor'},
    'GetStatus': {'lpdwStatus': 'pdwStatus'},
    'Lock': {'ppvAudioPtr1': 'pvAudioPtr1', 'pdwAudioBytes1': 'dwAudioBytes1', 'ppvAudioPtr2': 'pvAudioPtr2', 'pdwAudioBytes2': 'dwAudioBytes2'},
    'Play': {'dwReserved2': 'dwPriority'},
    'SetFormat': {'lpcfxFormat': 'format'},
    'Unlock': {'dwAudioPtr2': 'dwAudioBytes2'},
}


def directsound_public_shape(text):
    """`text` with what `Sound_Player`'s public records have always had: signed integers, the `IUnknown` member named
    `unknown`, and `WAVEFORMATEXTENSIBLE`'s sample union reached through the record."""
    for pattern, replacement, expected in ((r'\bu(16|32)\b(?![^\n]*\n    return this\.vtable\.(AddRef|Release))', r's\1', None), (r'\biunknown\b', 'unknown', None),
                                           (r'^    Samples: union \{$', '    using Samples: union {', 1)):
        text, count = re.subn(pattern, replacement, text, flags=re.M)
        if count == 0 or expected is not None and count != expected:
            sys.exit(f'dsound.h: `{pattern}` matched {count} times; update directsound_public_shape')

    def buffer_methods(table):
        lines = table.group(0).replace('using vtable: IUnknown_VTable;', 'using base: IUnknown_VTable;').splitlines(True)
        for index, line in enumerate(lines):
            method = re.match(r'    (\w+): #type \(', line)
            if method is None:
                continue
            line = line.replace('(this: *IDirectSoundBuffer8', '(buffer: *IDirectSoundBuffer8')
            for header, public in DIRECTSOUND_BUFFER_PARAMETERS.get(method[1], {}).items():
                line, count = re.subn(rf'\b{header}:', f'{public}:', line)
                if count != 1:
                    sys.exit(f'dsound.h: `{method[1]}` has no parameter `{header}`; update DIRECTSOUND_BUFFER_PARAMETERS')
            lines[index] = line
        return ''.join(lines)

    text, count = re.subn(r'^IDirectSoundBuffer8_VTable :: struct .*?^\}$', buffer_methods, text, flags=re.M | re.S)
    if count != 1:
        sys.exit('dsound.h: `IDirectSoundBuffer8` has no method table; update directsound_public_shape')
    return text


def without_unused_basic(text):
    """`text` without the import of `Basic` the generator adds when the headers it read name a 128-bit integer, if no
    declaration it wrote does: `Basic` imports `internal/libc`, which loads these files.

    >>> without_unused_basic('a :: () -> s32;\n\n#scope_file\n#import "Basic";\n')
    'a :: () -> s32;\n\n#scope_file\n'
    """
    if re.search(r'\b[SU]128\b', text):
        return text
    return text.replace('#import "Basic";\n', '')


def cpu_reading(name):
    """(the file all CPUs share, the CPU) of a file that is one CPU's reading, else None.

    >>> cpu_reading('declarations/linux-x64.jai')
    ('declarations/linux.jai', 'x64')
    >>> cpu_reading('declarations/windows-arm64-debug.jai')
    ('declarations/windows-debug.jai', 'arm64')
    >>> cpu_reading('declarations/linux.jai')
    """
    found = CPU_FILE.match(name)
    return (found['stem'] + (found['group'] or '') + '.jai', found['cpu']) if found else None


def os_reading(windows_prefix):
    """The classifier of an `OS_MERGED` module: the file for every system, and which reading this one is.

    >>> os_reading('declarations/windows')('declarations/windows-prototypes.jai')
    ('declarations-prototypes.jai', 'windows')
    >>> os_reading('declarations/windows')('declarations/linux-x86-prototypes.jai')
    ('declarations-prototypes.jai', 'linux-x86')
    >>> os_reading('declarations/windows')('declarations.jai')
    ('declarations.jai', 'other')
    """
    def classify(name):
        if name.startswith(windows_prefix):
            return 'declarations' + name[len(windows_prefix):], 'windows'
        found = cpu_reading(name)
        if found and found[0].startswith('declarations/linux'):
            return 'declarations' + found[0][len('declarations/linux'):], 'linux-' + found[1]
        return name, 'other'
    return classify


# Modules whose types differ on Windows, where `long` is 32 bits. They also get `declarations/windows.jai`,
# generated against the MinGW-w64 C library headers, which lay types out as MSVC does.
WINDOWS = {'freetype', 'Vulkan', 'Curl', 'nvidia_aftermath', 'ImGui'}

# C++ modules whose Windows library is built with MSVC, so its symbols carry the MSVC decoration.
MSVC_CXX = {'ImGui'}

# COM interfaces whose methods return structs. MinGW-w64 declares them with a trailing result pointer, a workaround
# for its own ABI; Microsoft's takes the pointer after `this` for a method declared as returning the struct, so these
# modules are read in the by-value form (by-value-aggregate-returns.h) and jaic passes the pointer.
BY_VALUE_RETURNS = {'d3d12'}

# `Windows` is one file per CPU, each parsed for that CPU's MinGW-w64 target: the thread context (`CONTEXT`) and its
# constants are the CPU's own. `Windows` is loaded by the one for the target.
WINDOWS_CPUS = {'x64': 'x86_64-w64-mingw32', 'arm64': 'aarch64-w64-mingw32'}

# Modules written as one file per target: the module they belong to, and for each file its clang arguments.
TARGETS = {
    'POSIX_macos': ('POSIX', [('declarations/macos-arm64.jai', [macos_target('arm64')]),
                              ('declarations/macos-x64.jai', [macos_target('x86_64')])]),
    'POSIX_ios': ('POSIX', [('declarations/ios-arm64.jai', [ios_target('arm64')]),
                            ('declarations/ios-x64.jai', [ios_target('x86_64', simulator=True)])]),
    'Cocoa': ('Objective_C/AppKit', [('symbols.jai', [macos_target()])]),
    'IOS_Symbols': ('Extensions/iOS_App', [('symbols.jai', [ios_target()])]),
    'Os_Log': ('internal/runtime/os-log', [('declarations.jai', [ios_target()])]),
    'Foundation_Symbols': ('Objective_C', [('symbols.jai', [macos_target()])]),
    'ObjC_Runtime': ('internal/bindings/objc-sdk', [('declarations/macos-arm64.jai', [macos_target('arm64')]),
                                                    ('declarations/macos-x64.jai', [macos_target('x86_64')])]),
}

# `POSIX_linux` is one file per CPU, each read from that CPU's glibc and kernel headers (the `debian_sysroot` pin):
# the clang target, the folder the C library keeps that CPU's headers in and the defines that give 32-bit
# systems the 64-bit file offsets and times the stdlib uses. Debian ships no big-endian PowerPC: its headers
# are read for the little-endian target, which lays its records out as the big-endian one does.
LINUX_CPUS = {
    'x64': ('x86_64-unknown-linux-gnu', 'x86_64-linux-gnu', []),
    'x86': ('i686-unknown-linux-gnu', 'i386-linux-gnu', ['-D_FILE_OFFSET_BITS=64', '-D_TIME_BITS=64']),
    'arm': ('armv7-unknown-linux-gnueabihf', 'arm-linux-gnueabihf', ['-D_FILE_OFFSET_BITS=64', '-D_TIME_BITS=64']),
    'arm64': ('aarch64-unknown-linux-gnu', 'aarch64-linux-gnu', []),
    'powerpc64': ('powerpc64le-unknown-linux-gnu', 'powerpc64le-linux-gnu', []),
    's390x': ('s390x-unknown-linux-gnu', 's390x-linux-gnu', []),
}

# Modules that have a Linux file per CPU like `POSIX_linux`, as the folder of the stdlib each is written to. `X11` has
# no other file; `Curl`, `freetype`, `Vulkan`, `ImGui` and `nvidia_aftermath` keep `declarations.jai` for the Mac, which only a Mac writes.
HOST_AND_LINUX = {'Curl', 'freetype', 'stb_image', 'Vulkan', 'ImGui', 'nvidia_aftermath', *LAYOUT_MODULES}
LINUX_MODULES = {'POSIX_linux': 'POSIX', 'Curl': 'Curl', 'freetype': 'freetype', 'stb_image': 'stb_image', 'Vulkan': 'Vulkan', 'ImGui': 'ImGui',
                 'nvidia_aftermath': 'nvidia_aftermath', 'X11': 'X11', **{name: name for name in LAYOUT_MODULES}}

# Modules with a WebAssembly file, `declarations/wasm.jai`, and the library of tools/bindings/sources.json they bind.
# Their headers are read for each memory width as `build_native_libs.py` compiles the library for it: freestanding,
# against the C library header of tools/native_libs/wasm, with the defines of the library's `wasm` section.
WASM_MODULES = {'freetype': 'freetype', 'harfbuzz': 'harfbuzz'}
WASM_SUPPORT = ROOT / 'tools' / 'native_libs' / 'wasm'

# `POSIX_android` is one file per CPU, each read from the NDK sysroot (the `android_ndk` pin): the clang target (the
# lowest API level the stdlib supports) and the folder of the sysroot that holds that CPU's headers.
ANDROID_CPUS = {
    'arm64': ('aarch64-linux-android21', 'aarch64-linux-android'),
    'x64': ('x86_64-linux-android21', 'x86_64-linux-android'),
}

# Android modules read from the NDK sysroot, and the folder of the stdlib each one is written to. The 64-bit
# CPUs agree on every layout these headers use, so one CPU's headers stand for both.
ANDROID_MODULES = {'Android': 'Android', 'Android_AAudio': 'Android/AAudio', 'Android_EGL': 'Android/EGL', 'Android_GLES': 'Android/GLES',
                   'Android_Netdb': 'internal/bindings/android-netdb', 'Android_Random': 'internal/bindings/android-random'}

# The API level a module is read for where it is not the lowest one.
ANDROID_LEVELS = {'Android_Netdb': 28, 'Android_Random': 28}

# Modules read from the macOS SDK on the host, which only a Mac can generate. Their headers name the SDK as `@sdk/...`.
HOST_SDK = {'GL_Stdio_macos', 'Libc_macos', 'Libc_ios', 'macOS', 'POSIX_macos', 'POSIX_ios', 'Metal', 'ObjC_Runtime', 'Cocoa', 'Foundation_Symbols', 'IOS_Symbols', 'Os_Log'}

# Modules read from the iPhoneOS SDK of the same Xcode instead (`xcrun --sdk iphoneos`), pinned by `host.ios_sdk`.
IOS_SDK = {'Libc_ios', 'IOS_Symbols', 'Os_Log', 'POSIX_ios'}

# Modules that also read the iPhoneSimulator SDK, for the Intel simulator.
IOS_SIMULATOR_SDK = {'POSIX_ios'}

# Modules that exist only on Windows: one `declarations.jai`, generated against the MinGW-w64 headers.
WINDOWS_ONLY = {'DirectSound', 'dxgi', 'd3d_common', 'd3d11_shader', 'd3d12_shader', 'd3d_compiler', 'd3d11', 'd3d12', 'Windows', 'dxc_compiler', 'Crash_Windows', 'C_Runtime_Windows', 'Winsock'}

# Modules read from wasi-libc's headers, and the file of each, without the CPU.
WASI_MODULES = {'WASI_Libc': 'declarations', 'WASI_Socket_Libc': 'socket-wasm-libc'}
# Leaves out `wasi/api.h`, the raw preview 1 interface, by its include guard: it asserts the layouts of 32-bit memory,
# so no header that includes it reads for wasm64, and none of the bound functions is declared there.
WASI_DEFINES = ['-D__wasi_api_h']

# Modules read once for each system and written as one file: what the systems read alike once, and each difference in
# an `#if OS` block (`merge_systems.py`).
MERGED = {'SDL3'}

# The C source of the wrappers for what a `MERGED` module's headers define `static`, which its native library is built with.
WRAPPERS = {'SDL3': 'tools/native_libs/sdl3/inline.c'}

# Modules that read a header of this repository besides their pinned ones (named `@repo/...`).
REPO_HEADERS = {'mbedtls', 'rpmalloc2', 'Wasm_Host'}

# The Linux CPUs `Extensions/Tls` runs on (mbedTLS has no 32-bit build). One `declarations.jai` serves every system and
# CPU, so the generator also reads the library's headers for each of them and stops when a reading differs from the
# host's: a layout that depends on the system would need a file of its own.
MBEDTLS_LINUX_CPUS = ('x64', 'arm64', 'powerpc64', 's390x')


def layout_readings(windows):
    """How `mbedtls` is read besides the host: (name, system, clang arguments, sysroot)."""
    readings = [('macos-x64', 'OS', [macos_target('x86_64')], None),
                ('windows-x64', 'Operating_System_Tag.WINDOWS', windows, None),
                ('windows-arm64', 'Operating_System_Tag.WINDOWS',
                 ['--target=aarch64-w64-mingw32' if a.startswith('--target=') else a for a in windows], None)]
    for cpu in MBEDTLS_LINUX_CPUS:
        triple, multiarch, defines = LINUX_CPUS[cpu]
        root = debian_sysroot(MANIFEST.pin('debian_sysroot'), cpu, multiarch)
        readings.append((f'linux-{cpu}', 'Operating_System_Tag.LINUX',
                         [f'--target={triple}', '-nostdlibinc', f'-isystem{root / "usr/include"}', *defines], root))
    return readings


# The parts of the GL module's declarations that gl_procedures.py merges into `GL`'s own output.
GL_PARTS = {'GL_WGL', 'GL_GLX'}


def aftermath_headers(source, sdk, scratch):
    """The folder of the Aftermath SDK's headers, from `sdk`: one of the pinned archives or the folder it unpacks to.

    The SDK is behind an NVIDIA login, so it is never downloaded. An archive is checked against the pinned hash;
    a folder must carry the name of a pinned archive.
    """
    archives = source['archives']
    if sdk.is_file():
        digest = hashlib.sha256(sdk.read_bytes()).hexdigest()
        if digest not in {archive['sha256'] for archive in archives.values()}:
            sys.exit(f'{sdk} is none of the archives pinned as nsight_aftermath in tools/bindings/sources.json')
        out = scratch / 'aftermath'
        if zipfile.is_zipfile(sdk):
            with zipfile.ZipFile(sdk) as archive:
                archive.extractall(out, [name for name in archive.namelist() if name.startswith('include/')])
        else:
            with tarfile.open(sdk) as archive:
                archive.extractall(out, [member for member in archive.getmembers() if member.name.startswith('include/')])
        return out
    stems = {Path(archive['url']).stem.lower() for archive in archives.values()}
    stems |= {Path(stem).stem.lower() for stem in stems}
    if sdk.name.lower() not in stems or not (sdk / 'include/GFSDK_Aftermath.h').is_file():
        sys.exit(f'{sdk} is not an unpacked archive pinned as nsight_aftermath in tools/bindings/sources.json')
    return sdk


def deb_files(package):
    """The members of a Debian package, as (name, bytes): the package is an `ar` archive."""
    if package[:8] != b'!<arch>\n':
        sys.exit('a pinned .deb is not an ar archive')
    offset = 8
    while offset < len(package):
        name = package[offset:offset + 16].decode().strip()
        size = int(package[offset + 48:offset + 58])
        offset += 60
        yield name, package[offset:offset + size]
        offset += size + size % 2


def debian_sysroot(source, cpu, multiarch):
    """The folder holding `usr/include` of the glibc and kernel headers pinned as `debian_sysroot`, for `cpu`.

    The packages are downloaded once, checked against their hashes and unpacked below `JACKET_BINDINGS_SDK`
    (default: the bindings cache); only the headers and the licences are kept. Debian keeps the headers of one CPU
    in a folder named for it (`multiarch`); they are moved up, as in a sysroot that holds a single CPU.
    """
    packages = source['sysroots'][cpu]['packages']
    base = Path(os.environ.get('JACKET_BINDINGS_SDK', CACHE)) / 'debian_sysroot' / cpu
    stamp = hashlib.sha256(''.join(package['sha256'] for package in packages).encode()).hexdigest()
    done = base / '.sha256'
    if done.exists() and done.read_text(encoding="utf-8") == stamp:
        return base
    shutil.rmtree(base, ignore_errors=True)
    for package in packages:
        data = pinned(package['url'], package['sha256'], f'pinned/{package["sha256"]}').read_bytes()
        for name, member in deb_files(data):
            if not name.startswith('data.tar'):
                continue
            with tarfile.open(fileobj=io.BytesIO(member), mode='r:*') as tar:
                wanted = [entry for entry in tar.getmembers()
                          if entry.name.startswith(('./usr/include/', './usr/share/doc/')) and not entry.isdev()]
                tar.extractall(base, wanted, filter='data')
    shutil.copytree(base / 'usr/include' / multiarch, base / 'usr/include', dirs_exist_ok=True)
    shutil.rmtree(base / 'usr/include' / multiarch)
    done.write_text(stamp, encoding="utf-8")
    return base


def ndk_sysroot(source, cpu, multiarch):
    """The folder holding `usr/include` of the NDK sysroot pinned as `android_ndk`, for `cpu`.

    The archive is downloaded once and checked against its hash; only the sysroot's headers (not the C++
    library's), the native app glue and the licences are unpacked below `JACKET_BINDINGS_SDK`. The NDK keeps the
    headers of one CPU in a folder named for it (`multiarch`); they are moved up, as in a sysroot of a single CPU.
    """
    archive = source['archive']
    base = Path(os.environ.get('JACKET_BINDINGS_SDK', CACHE)) / 'android_ndk' / cpu
    done = base / '.sha256'
    if done.exists() and done.read_text(encoding="utf-8") == archive['sha256']:
        return base
    shutil.rmtree(base, ignore_errors=True)
    data = pinned(archive['url'], archive['sha256'], f'pinned/{archive["sha256"]}')
    prefix = f'{archive["root"]}/{source["sysroot"]}/usr/include/'
    glue = f'{archive["root"]}/{source["native_app_glue"]}/'
    with zipfile.ZipFile(data) as unzip:
        for member in unzip.infolist():
            name = member.filename
            if member.is_dir():
                continue
            if name.startswith(prefix) and not name.startswith(prefix + 'c++/'):
                target = base / 'usr/include' / name[len(prefix):]
            elif name.startswith(glue):
                target = base / 'native_app_glue' / name[len(glue):]
            elif name in [f'{archive["root"]}/{license}' for license in source['license']]:
                target = base / name[len(archive['root']) + 1:]
            else:
                continue
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(unzip.read(member))
    shutil.copytree(base / 'usr/include' / multiarch, base / 'usr/include', dirs_exist_ok=True)
    for other in (base / 'usr/include').glob('*-linux-android*'):
        shutil.rmtree(other)
    done.write_text(archive['sha256'], encoding='utf-8')
    return base


# The SDK `--unpinned-sdk` names. Set only for a run that writes development output (see `macos_sdk`).
UNPINNED_SDK = None
UNPINNED_NOTE = '// Generated from an unpinned SDK for local development: never commit this file.\n'


UNPINNED_IOS_SDK = None
UNPINNED_IOS_SIMULATOR_SDK = None


def ios_sdk(simulator=False):
    """The folder of the iPhoneOS SDK of the pinned Xcode (the iPhoneSimulator one for the simulator, which the Intel
    simulator's headers come from), checked as `macos_sdk` checks the macOS one. `--unpinned-ios-sdk` is the development
    override of the iPhoneOS one and `--unpinned-ios-simulator-sdk` of the other."""
    override = UNPINNED_IOS_SIMULATOR_SDK if simulator else UNPINNED_IOS_SDK
    if override:
        return str(override)
    pin = MANIFEST.host('ios_simulator_sdk' if simulator else 'ios_sdk')
    sdk = os.environ.get('IOS_SIMULATOR_SDKROOT' if simulator else 'IOS_SDKROOT') or subprocess.run(
        ['xcrun', '--sdk', 'iphonesimulator' if simulator else 'iphoneos', '--show-sdk-path'],
        capture_output=True, text=True, check=True, encoding='utf-8').stdout.strip()
    key ='ios_simulator_sdk' if simulator else 'ios_sdk'
    xcode.require_sdk(sdk, pin['minimum_version'], key)
    xcode.require_sdk_hash(sdk, pin['headers_sha256'], key)
    return sdk


def macos_sdk():
    """The folder of the macOS SDK: `SDKROOT` when set, else the one `xcrun` selects. It must be the SDK the manifest
    pins (`host.macos_sdk`, the one of the Xcode in `.github/pins.json`) and match its hash; any other stops the run.
    `--unpinned-sdk` is the one way around that: a development aid for a Mac without the pinned Xcode, whose output
    carries `UNPINNED_NOTE` so that `--check` and the repository checks reject it."""
    if UNPINNED_SDK:
        return str(UNPINNED_SDK)
    sdk = os.environ.get('SDKROOT') or subprocess.run(['xcrun', '--show-sdk-path'], capture_output=True, text=True,
                                                      check=True, encoding='utf-8').stdout.strip()
    xcode.require_sdk(sdk, MANIFEST.host('macos_sdk')['minimum_version'])
    xcode.require_sdk_hash(sdk, MANIFEST.host('macos_sdk')['headers_sha256'])
    return sdk


def header_comment(sources, ios=False, simulator=False):
    """The lines after the generator's own at the start of a generated file: where its headers come from. A module without
    pinned sources reads the macOS SDK, or the iPhoneOS one when `ios` (and the iPhoneSimulator one beside it when `simulator`).

    >>> print(header_comment([{'repository': 'lz4/lz4', 'revision': 'v1.10.0'}]), end='')
    // From the headers of lz4/lz4 v1.10.0, pinned in tools/bindings/sources.json.
    // Regenerate with tools/bindings/generator/generate.py; do not edit.
    >>> print(header_comment([{'source': 'repo', 'local': 'stdlib/internal/audio/native'}]), end='')
    // From the headers of this repository's stdlib/internal/audio/native, pinned in tools/bindings/sources.json.
    // Regenerate with tools/bindings/generator/generate.py; do not edit.
    >>> print(header_comment([], ios=True, simulator=True), end='')
    // From the headers of the iPhoneOS and iPhoneSimulator SDKs of the pinned Xcode, found with `xcrun --sdk iphoneos --show-sdk-path`.
    // Regenerate with tools/bindings/generator/generate.py; do not edit.
    >>> print(header_comment([], ios=True), end='')
    // From the headers of the iPhoneOS SDK of the pinned Xcode, found with `xcrun --sdk iphoneos --show-sdk-path`.
    // Regenerate with tools/bindings/generator/generate.py; do not edit.
    """
    if not sources and ios and simulator:
        return ('// From the headers of the iPhoneOS and iPhoneSimulator SDKs of the pinned Xcode, found with `xcrun --sdk iphoneos --show-sdk-path`.\n'
                '// Regenerate with tools/bindings/generator/generate.py; do not edit.\n')
    if not sources and ios:
        return ('// From the headers of the iPhoneOS SDK of the pinned Xcode, found with `xcrun --sdk iphoneos --show-sdk-path`.\n'
                '// Regenerate with tools/bindings/generator/generate.py; do not edit.\n')
    if not sources:
        return ('// From the headers of the macOS SDK of the pinned Xcode, found with `xcrun --show-sdk-path`.\n'
                '// Regenerate with tools/bindings/generator/generate.py; do not edit.\n')
    names = ', '.join(f"this repository's {source['local']}" if source.get('source') == 'repo'
                      else f'{source["repository"]} {source["revision"]}' for source in sources)
    return (f'// From the headers of {names}, pinned in {SOURCES.relative_to(ROOT).as_posix()}.\n'
            '// Regenerate with tools/bindings/generator/generate.py; do not edit.\n')


def mingw_header(pinned, scratch):
    """A folder holding the `_mingw.h` of the pinned MinGW-w64 headers, filled in from their template with the
    defaults `configure.ac` gives (Windows 10 and the Universal C Runtime)."""
    template = (pinned / 'mingw-w64-headers/crt/_mingw.h.in').read_text(encoding='utf-8')
    folder = scratch / 'mingw'
    folder.mkdir(exist_ok=True)
    text = template.replace('@DEFAULT_WIN32_WINNT@', '0xa00').replace('@DEFAULT_MSVCRT_VERSION@', '0xE00')
    (folder / '_mingw.h').write_text(text, encoding='utf-8')
    return folder


def require(path, hint):
    if not path.is_file():
        sys.exit(f'{path} does not exist; {hint}')
    return path


def windows_arguments(target='x86_64-w64-mingw32'):
    """The clang arguments that parse headers for x64 Windows: its target and the MinGW-w64 C headers."""
    gcc = require_tool(MINGW_PREFIXES['windows-x64-mingw'] + '-gcc',
                       'install MinGW-w64 (brew install mingw-w64, or apt install gcc-mingw-w64-x86-64)')
    listing = subprocess.run([gcc, '-xc', '-E', '-v', '-'], input='', capture_output=True, text=True,
                             check=True, encoding='utf-8').stderr
    folders = listing.split('#include <...> search starts here:\n', 1)[1].split('End of search list.', 1)[0].split()
    # GCC's own folders hold its compiler headers; clang brings its own.
    folders = [folder for folder in folders if '/lib/gcc/' not in folder or folder.endswith('-mingw32/include')]
    return [f'--target={target}', '-nostdlibinc', *(f'-isystem{folder}' for folder in folders)]


def msvc_arguments(arguments):
    """`arguments` retargeted to the MSVC ABI, which decorates C++ names as the Windows libraries do. The
    MinGW-w64 headers still serve; they spell their attributes the GCC way, so the compiler says it is GCC."""
    return ['--target=x86_64-pc-windows-msvc' if a.startswith('--target=') else a for a in arguments] + [
        '-D__GNUC__=11', '-D__GNUC_MINOR__=1']


def by_value_returns(arguments):
    """`arguments` with the header that makes MinGW-w64 declare COM methods that return a struct by value."""
    return [*arguments, '-include', str(Path(__file__).with_name('by-value-aggregate-returns.h'))]


def com_identifiers(text, include):
    """The identifier of each COM interface in `text`, as a constant named `<interface>_UUID`.

    The headers give an interface its identifier in `__CRT_UUID_DECL`, which the generator cannot read; the
    `IID_` objects they declare are in a static library, not in the DLL.
    """
    declared = re.compile(r'^__CRT_UUID_DECL\((\w+),\s*(0x\w+),\s*(0x\w+),\s*(0x\w+),([^)]*)\)', re.M)
    found = {}
    for header in sorted(include.glob('*.h')):
        for name, a, b, c, rest in declared.findall(header.read_text(errors='replace', encoding='utf-8')):
            tail = [int(part, 16) for part in rest.replace('\n', ' ').split(',')]
            found[name] = (f'{int(a, 16):08x}-{int(b, 16):04x}-{int(c, 16):04x}-{tail[0]:02x}{tail[1]:02x}-'
                           + ''.join(f'{byte:02x}' for byte in tail[2:]))
    lines = [f'{name}_UUID :: "{found[name]}";' for name in re.findall(r'^(I\w+) :: struct', text, re.M) if name in found]
    return '\n' + '\n'.join(lines) + '\n' if lines else ''


def dxc_identifiers(header):
    """The identifiers `dxcapi.h` declares with macros and initialised constants, as `GUID` constants.

    An interface's identifier is the argument of `CROSS_PLATFORM_UUIDOF`, written `<interface>_UID`; a class
    identifier is the initialiser of a `CLSID_SCOPE const` object, kept under its own name. The generator reads
    neither.
    """
    def guid(a, b, c, tail):
        bytes_ = ', '.join(f'0x{int(part, 16):02X}' for part in tail)
        return f'GUID.{{ 0x{int(a, 16):08X}, 0x{int(b, 16):04X}, 0x{int(c, 16):04X}, .[{bytes_}] }}'

    lines = []
    for name, text in re.findall(r'^CROSS_PLATFORM_UUIDOF\((\w+),\s*"([0-9a-fA-F-]+)"\)', header, re.M):
        parts = text.split('-')
        tail = [parts[3][i:i + 2] for i in (0, 2)] + [parts[4][i:i + 2] for i in range(0, 12, 2)]
        lines.append(f'{name}_UID :: {guid(parts[0], parts[1], parts[2], tail)};')
    declared = re.compile(r'^CLSID_SCOPE const \w+ (CLSID_\w+) = \{\s*(0x\w+),\s*(0x\w+),\s*(0x\w+),\s*\{([^}]*)\}', re.M)
    for name, a, b, c, rest in declared.findall(header):
        lines.append(f'{name} :: {guid(a, b, c, [part.strip() for part in rest.replace(chr(10), " ").split(",")])};')
    for name, other in re.findall(r'^CLSID_SCOPE const \w+ (CLSID_\w+) = (CLSID_\w+);', header, re.M):
        lines.append(f'{name} :: {other};')
    return '\n' + '\n'.join(lines) + '\n'


# The DLLs whose exports win when two import definitions list the same name, most used first.
WINDOWS_DLL_ORDER = ['kernel32', 'user32', 'gdi32', 'advapi32', 'shell32', 'ole32', 'oleaut32', 'comctl32', 'comdlg32']


def windows_libraries(mingw):
    """The `function identifier dll` lines for the Windows module, read from the import definitions of the MinGW-w64
    C runtime: the library each exported function is in. A DLL named by more than one definition keeps the first."""
    definitions = {}
    folder = mingw / 'mingw-w64-crt/lib-common'
    for path in sorted(folder.glob('*.def*')):
        if path.name.startswith('api-ms-') or '_windowsapp' in path.name or '_onecore' in path.name:
            continue
        library, exports, names = None, False, []
        for line in path.read_text(errors='replace', encoding='utf-8').splitlines():
            line = line.split(';')[0].strip()
            match = re.match(r'LIBRARY\s+"?([\w.-]+?)(?:\.dll)?"?\s*$', line, re.I)
            if match:
                library = match.group(1).lower()
            elif line == 'EXPORTS':
                exports = True
            elif exports and line and not line.startswith('#'):
                name = re.match(r'(?:F\w*\()?([A-Za-z_]\w*)', line)
                if name:
                    names.append(name.group(1))
        if library and library != 'ucrtbase' and not library.startswith(('msvcr', 'vcruntime')):
            definitions.setdefault(library, set()).update(names)
    order = [name for name in WINDOWS_DLL_ORDER if name in definitions]
    order += sorted(set(definitions) - set(order))
    owner = {}
    for library in order:
        for name in sorted(definitions[library]):
            owner.setdefault(name, library)
    return ''.join(f'{name} {re.sub(r"\W", "_", library)} {library}\n' for name, library in sorted(owner.items()))


def windows_optional_arguments(source):
    """The `function parameter...` lines for the Windows module: the parameters of each function that the pinned
    Windows metadata marks optional, read from the winmd file inside the release package."""
    archive = source['archive']
    package = pinned(archive['url'], archive['sha256'], f'pinned/{archive["sha256"]}')
    with zipfile.ZipFile(package) as unzip:
        found = winmd.optional_parameters(unzip.read(source['winmd']))
    return ''.join(f'{name} {" ".join(names)}\n' for name, names in sorted(found.items()) if names)


# The constants the compiler declares in every program. A type of the same name in a module would hide them there,
# so `#if OS == .WINDOWS` in the module would read the type (the metadata has an `OS` enum, for `IsOS`).
COMPILER_NAMES = {'OS', 'CPU', 'BUILD_OS', 'BUILD_CPU', 'ARCHITECTURE', 'IS_CROSS_COMPILING'}


C_INTEGER_WORDS = {'signed', 'unsigned', 'char', 'short', 'int', 'long', '__int8', '__int16', '__int32', '__int64', '__LONG32'}


def integer_typedefs(headers):
    """The typedef names the header texts `headers` declare as integer types, directly or through each other.

    >>> sorted(integer_typedefs(['typedef unsigned __LONG32 ULONG;', 'typedef ULONG DWORD;', 'typedef void *HANDLE;']))
    ['DWORD', 'ULONG']
    """
    typedef = re.compile(r'\btypedef\s+([A-Za-z_][\w\s]*?)\s+(\w+)\s*;')
    found = [(base.split(), name) for text in headers for base, name in typedef.findall(text)]
    integers, grown = set(), True
    while grown:
        grown = False
        for words, name in found:
            if name not in integers and all(word in C_INTEGER_WORDS or word in integers for word in words):
                integers.add(name)
                grown = True
    return integers


def windows_metadata_types(source, include):
    """The lines of the metadata types file for the Windows module (`metadata_types_file` in generate.jai): the
    enums and booleans of the pinned Windows metadata, the parameters it gives one of them, and the typedefs the
    headers in `include` spell one with (`#define BOOL WINBOOL`)."""
    archive = source['archive']
    package = pinned(archive['url'], archive['sha256'], f'pinned/{archive["sha256"]}')
    with zipfile.ZipFile(package) as unzip:
        data = unzip.read(source['winmd'])
    # Flags are left out unless public code names one of their members (`.SRCCOPY`): code combines them into integer
    # variables before the call (`style := WS_POPUP | ...`), and a variable does not convert to an enum. A choice of
    # one named value is passed as that name. `windows-types.json` lists the exceptions both ways.
    table = windows_types.load()
    every = {**winmd.enums(data), **winmd.booleans(data)}
    keep = windows_types.flag_enums(table)
    types = {name: enum for name, enum in every.items()
             if (not enum.flags or name in keep) and name not in COMPILER_NAMES}
    public = windows_types.names(table)
    lines = []
    for name, enum in sorted(types.items()):
        members, seen = [], set()
        for member, value in enum.members:
            if member in seen or not re.fullmatch(r'[A-Za-z_]\w*', member):
                continue
            seen.add(member)
            members.append(f'{member} {hex(value) if enum.flags and value >= 0 else value}')
        if members:
            lines.append(f'enum {public.get(name, name)} {enum.integer} {"flags" if enum.flags else "plain"} {" ".join(members)}')
    headers = [header.read_text(errors='replace', encoding='utf-8') for header in sorted(include.glob('*.h'))]
    spelled = re.compile(r'^\s*#\s*define\s+(\w+)\s+([A-Za-z_]\w*)\s*$', re.M)
    for text in headers:
        for name, typedef in spelled.findall(text):
            if name in types:
                lines.append(f'alias {typedef} {public.get(name, name)}')
    # A member the header writes as a cast to an integer type (`#define STD_ERROR_HANDLE ((DWORD)-12)`, `#define
    # SRCCOPY (DWORD)0x00CC0020`) is written as its untyped value, so that it converts to the enum as the member's
    # name does.
    members = {member: value for enum in types.values() for member, value in enum.members}
    integers = integer_typedefs(headers)
    cast = re.compile(r'^\s*#\s*define\s+(\w+)\s+(?:\(\s*\(\s*(\w+)\s*\)\s*[-~]?\s*\w+\s*\)'
                      r'|\(\s*(\w+)\s*\)\s*[-~]?\s*\w+)\s*$', re.M)
    for text in headers:
        for name, wrapped, bare in cast.findall(text):
            typedef = wrapped or bare
            if name in members and typedef in integers:
                lines.append(f'untyped {name} {members[name]}')
    chosen = windows_types.apply(table, winmd.parameter_types(data, set(types)), every)
    for function, parameters in sorted(chosen.items()):
        lines.extend(f'parameter {function} {parameter} {public.get(name, name)}'
                     for parameter, name in sorted(parameters.items()))
    return ''.join(line + '\n' for line in lines)


def require_pinned_libclang():
    """Exit with an install hint unless the libclang staged beside Bindings_Generator comes from the pinned LLVM.

    The generator links `stdlib/internal/developer-tools/clang-bindings/libclang`. When that file is missing,
    jaic links the selected Xcode's libclang instead, an older one whose output differs, so it is required here.
    """
    if sys.platform not in ('darwin', 'linux'):
        return
    folder = ROOT / 'stdlib/internal/developer-tools/clang-bindings'
    hint = (f'stage LLVM {llvm.major()}\'s libclang with `DEVELOPER_TOOLS_LLVM_PREFIX=<LLVM {llvm.major()} install> '
            'python3 tools/developer_checks/build_developer_bindings.py` (Homebrew\'s '
            f'llvm@{llvm.major()}, apt\'s libclang-{llvm.major()}-dev; docs/maintainers/tools/llvm-setup.md)')
    if sys.platform == 'darwin':
        manifest = folder / 'runtime-sdk.json'
        if not (folder / 'libclang.dylib').is_file() or not manifest.is_file():
            sys.exit(f'no libclang is staged in {folder.relative_to(ROOT)}; {hint}')
        source = Path(json.loads(manifest.read_text(encoding="utf-8"))['libclang.dylib']['sdk_image'])
    else:
        staged = folder / 'libclang.so'
        if not staged.is_symlink() and not staged.is_file():
            sys.exit(f'no libclang is staged in {folder.relative_to(ROOT)}; {hint}')
        if libclang_stage.from_llvm(staged, llvm.major()) is None:
            sys.exit(f'the staged libclang comes from {staged.resolve()}, which is not LLVM {llvm.major()}; {hint}')
        return
    if not (source.parent / 'clang' / llvm.major()).is_dir():
        sys.exit(f'the staged libclang comes from {source}, which is not LLVM {llvm.major()}; {hint}')


def driver(jaic, scratch, system):
    """The generator built for `system`, which the interpreter would run far too slowly on a large header."""
    exe = scratch / ('generate-' + system.replace('.', '-'))
    if not exe.exists():
        done = subprocess.run([str(jaic), str(DRIVER), '-o', '-exe', str(exe), '-add', f'BINDINGS_OS :: {system};'],
                              cwd=ROOT, env=stdlib_env(), capture_output=True, text=True, encoding='utf-8')
        if done.returncode != 0:
            sys.exit(f'generator build failed\n{done.stdout}{done.stderr}')
    return exe


def generate(module, jaic, jaifmt, scratch, system, clang_arguments, aftermath, raw_only=False, sdk=None, parts=None,
             wrappers=None):
    """The declarations of `module` for `system`, formatted. A module that sets `groups` in generate.jai also has some
    of its declarations in files of their own: `parts` receives their text, by group name. A module that sets
    `wrapper_prefix` also has C wrappers for what its headers define `static`: `wrappers`, a list, receives their source."""
    sources, folders = [], []
    for pin in MODULES[module]:
        if pin == 'debian_sysroot' and not sdk and module not in OS_MERGED:
            # A module with a file for the Mac or Windows too names the C library headers only in the Linux files.
            # One folded across systems names them in the one file every reading shares.
            continue
        library = MANIFEST.libraries().get(pin) or MANIFEST.data.get('repo_headers', {}).get(pin, {})
        if library.get('source') == 'repo':
            # One of our own libraries: its headers are beside its source in the repository, where sources.json says.
            sources.append(library)
            folders.append(f'{pin}={ROOT / library["local"]}')
            continue
        source = MANIFEST.pin(pin)
        sources.append(source)
        if 'sysroots' in source or 'sysroot' in source or 'winmd' in source:
            continue
        folder = aftermath_headers(source, aftermath, scratch) if 'archives' in source else fetch(source, CACHE / pin)
        folders.append(f'{pin}={folder}')
    if module in HOST_SDK and not sdk:
        folders.append('sdk=' + (ios_sdk() if module in IOS_SDK else macos_sdk()))
    if module in MERGED or module in REPO_HEADERS:
        # The wrappers of the module's macros are a C file of the repository, read as a header.
        folders.append(f'repo={ROOT}')
    if sdk:
        folders.append(f'sdk={sdk}')
    if module == 'SDL_syswm':
        # Alone in a folder, the header finds the others through the system folders, so only its declarations are bound.
        staged = scratch / 'sdl_syswm'
        staged.mkdir(exist_ok=True)
        (staged / 'SDL_syswm.h').write_text((Path(folders[0].split('=', 1)[1]) / 'include/SDL2/SDL_syswm.h').read_text(encoding='utf-8'), encoding='utf-8')
        folders.append(f'sdl_syswm={staged}')
    if module in ('C_Runtime_Windows', 'Winsock', 'Libc_windows', 'GL_Stdio_windows', 'DirectSound'):
        folders.append(f'mingw={mingw_header(Path(folders[0].split("=", 1)[1]), scratch)}')
    if module == 'Windows':
        (CACHE / 'windows-libraries.txt').write_text(windows_libraries(Path(folders[0].split('=', 1)[1])), encoding='utf-8')
        (CACHE / 'windows-optional-arguments.txt').write_text(
            windows_optional_arguments(MANIFEST.pin('win32metadata')), encoding='utf-8')
        (CACHE / 'windows-parameter-names.txt').write_text(windows_parameters.lines(windows_parameters.load()), encoding='utf-8')
        (CACHE / 'windows-members.txt').write_text(windows_members.lines(windows_members.load()), encoding='utf-8')
        (CACHE / 'windows-metadata-types.txt').write_text(windows_metadata_types(
            MANIFEST.pin('win32metadata'), Path(folders[0].split('=', 1)[1]) / 'mingw-w64-headers/include'), encoding='utf-8')
    header = scratch / (module + '.header')
    unpinned = (UNPINNED_IOS_SDK or UNPINNED_IOS_SIMULATOR_SDK) if module in IOS_SDK else UNPINNED_SDK
    header.write_text(header_comment(sources, ios=module in IOS_SDK, simulator=module in IOS_SIMULATOR_SDK) + (UNPINNED_NOTE if unpinned and module in HOST_SDK else ''), encoding='utf-8')
    extra = ['--', *clang_arguments] if clang_arguments else []
    exe = str(driver(jaic, scratch, system))
    groups = subprocess.run([exe, '--groups', module], cwd=ROOT, env=stdlib_env(), capture_output=True, text=True,
                            check=True, encoding='utf-8').stdout.split()
    texts = {}
    wrapper_file = scratch / (module + '-wrappers.c')

    def write(group):
        """The text of one group of the module's declarations, or of the module's own file for the empty group."""
        raw = scratch / (module + (f'-{group}' if group else '') + '.jai')
        selection = [f'--group={group}'] if group else []
        if wrappers is not None and not group:
            selection.append(f'--wrappers={wrapper_file}')
        done = subprocess.run([exe, *selection, module, str(raw), str(header), *folders, *extra],
                              cwd=ROOT, env=stdlib_env(), capture_output=True, text=True, encoding="utf-8")
        if done.returncode != 0:
            sys.exit(f'{module}: generation failed\n{done.stdout}{done.stderr}')
        for line in (done.stdout + done.stderr).splitlines():
            if group and 'Bindings_Generator: note:' in line:
                continue
            if 'error' in line.lower() or 'skipped' in line or 'Bindings_Generator: note:' in line:
                print(f'{module}: {line}', file=sys.stderr)
        if wrappers is not None and not group:
            wrappers.append(wrapper_file.read_text(encoding="utf-8"))
        text = raw.read_text(encoding="utf-8")
        if not raw_only and module not in PARTED:
            text = notes.add(text, notes.NOTES.get(module, {}))
        if module == 'dxc_compiler':
            header_text = (Path(folders[0].split('=', 1)[1]) / 'include/dxc/dxcapi.h').read_text(encoding='utf-8')
            text += '\n#scope_export\n' + dxc_identifiers(header_text)
        elif module in WINDOWS_ONLY:
            text += '\n#scope_export\n' + com_identifiers(text, Path(folders[0].split('=', 1)[1]) / 'mingw-w64-headers/include')
        if (module in function_macros.TYPE_ALIASES or module in function_macros.STATIC_INLINE or module in function_macros.RECORD_CONSTANTS) \
                and not raw_only and not group:
            pinned = dict(entry.split('=', 1) for entry in folders)
            text += '\n#scope_export\n' + function_macros.declarations(
                module, lambda pin, header: (Path(pinned[pin]) / header).read_text(errors='replace', encoding='utf-8'),
                lambda pin, folder: sorted(str(path.relative_to(pinned[pin])) for path in (Path(pinned[pin]) / folder).glob('*.h')))
        return text

    # The module's own file first, then each group of its declarations: the generator writes the declarations of
    # one group per run. A module in `PARTED` has all its declarations in groups, which run side by side.
    order = groups if module in PARTED else ['', *groups]
    with concurrent.futures.ThreadPoolExecutor(max_workers=PARALLEL if module in PARTED else 1) as pool:
        for group, text in zip(order, pool.map(write, order)):
            texts[group] = text
    if raw_only:
        return texts['']
    if module in PARTED and not raw_only:
        texts = notes.add_to_parts(texts, notes.NOTES.get(module, {}))
        if module == 'POSIX_linux':
            texts = {group: notes.plain_brackets(text) for group, text in texts.items()}
    for group, text in texts.items():
        texts[group] = subprocess.run([str(jaifmt), '--stdin', '--config', str(ROOT / 'jacket.toml')],
                                      input=text, capture_output=True, text=True, check=True, encoding='utf-8').stdout
    if module in PARTED:
        parts.update(texts)
        return ''
    # The members public code needs go in the formatted text, which is the file as written.
    texts[''] = member_aliases.add(texts[''], member_aliases.ALIASES.get(module, []))
    if parts is not None:
        parts.update({group: text for group, text in texts.items() if group})
    return texts['']


def system_readings(module, windows):
    """How a module in `MERGED` is read for each system: {system: (generator system, clang arguments, sysroot)}."""
    triple, multiarch, defines = LINUX_CPUS['x64']
    root = debian_sysroot(MANIFEST.pin('debian_sysroot'), 'x64', multiarch)
    return {
        'macos': ('OS', [macos_target(), '-isysroot', macos_sdk()], None),
        'linux': ('Operating_System_Tag.LINUX',
                  [f'--target={triple}', '-nostdlibinc', f'-isystem{root / "usr/include"}', *defines], root),
        'windows': ('Operating_System_Tag.WINDOWS', windows, None),
    }


def math_names():
    """The names the `Math` module declares: a part imports it only when it uses one (`INT8_MIN :: S8_MIN`)."""
    names = set()
    for file in (ROOT / 'stdlib/Math').glob('*.jai'):
        names |= part_imports.definitions(file.read_text(encoding="utf-8"))
    return names


def parts_folder(module):
    """The folder below `stdlib` that holds the parts of `module` and the name its parts are imported under."""
    return PART_FOLDERS.get(module, (PARTS_FOLDER, 'Posix'))


def written_by_hand(parts, module):
    """The text of the files beside the generated ones of each of `parts` (`extras.jai`, `stat.jai`): what a part
    declares by hand."""
    folder = ROOT / 'stdlib' / parts_folder(module)[0]
    return {part: ''.join(file.read_text(encoding="utf-8") for file in sorted((folder / part).glob('*.jai')) if file.name != 'module.jai')
            for part in parts}


def target_loader(targets):
    """The file that loads, for each of the files `targets` (`linux-x64.jai`), the one for the CPU being compiled for.

    >>> print(target_loader(['linux-x64.jai', 'linux-x86.jai']), end='')
    // Generated by tools/bindings/generator/generate.py; do not edit.
    <BLANKLINE>
    #if CPU == .X64 {
        #load "linux-x64.jai";
    }
    <BLANKLINE>
    #if ARCHITECTURE == .X86 {
        #load "linux-x86.jai";
    }
    """
    blocks = [f'#if {CPU_CONDITIONS[target[:-len(".jai")].split("-", 1)[1]]} {{\n    #load "{target}";\n}}\n'
              for target in targets]
    return '// Generated by tools/bindings/generator/generate.py; do not edit.\n\n' + '\n'.join(blocks)


def format_text(jaifmt, text):
    """`text` formatted with `jaifmt`, as the generator's own output is."""
    return subprocess.run([str(jaifmt), '--stdin', '--config', str(ROOT / 'jacket.toml')],
                          input=text, capture_output=True, text=True, check=True, encoding='utf-8').stdout


def group_file(name, group):
    """The file a group of the declarations of `name` is written to, beside it: `declarations-prototypes.jai` for
    the group `prototypes` of `declarations.jai`, `declarations/windows-debug.jai` for `debug` of `declarations/windows.jai`.

    >>> group_file('declarations/windows.jai', 'debug')
    'declarations/windows-debug.jai'
    """
    return name[:-len('.jai')] + f'-{group}.jai'


def generate_gl(jaic, jaifmt, scratch, windows):
    """The GL declarations: gl.h with the WGL and GLX extension procedures, merged by gl_procedures.py."""
    system = 'OS'
    raw = generate('GL', jaic, jaifmt, scratch, system, [], None, raw_only=True)
    wgl = generate('GL_WGL', jaic, jaifmt, scratch, 'Operating_System_Tag.WINDOWS', windows, None, raw_only=True)
    glx = generate('GL_GLX', jaic, jaifmt, scratch, system, [], None, raw_only=True)
    folders = {pin: fetch(MANIFEST.pin(pin), CACHE / pin) for pin in ('libglvnd', 'opengl_registry')}

    def read(pin, path):
        return (Path(folders[pin]) / path).read_text(errors='replace', encoding='utf-8')

    headers = {'gl': read('libglvnd', 'include/GL/gl.h'), 'glext': read('opengl_registry', 'api/GL/glext.h'),
               'wglext': read('opengl_registry', 'api/GL/wglext.h'), 'glxext': read('opengl_registry', 'api/GL/glxext.h')}

    def body(text):
        return text.split('#scope_export\n', 1)[1] if '#scope_export\n' in text else text

    head = raw.split('#scope_export\n', 1)[0] + '#scope_export\n'
    text = head + gl_procedures.declarations(body(raw), body(wgl), body(glx), headers)
    return windows_imports.narrow(subprocess.run([str(jaifmt), '--stdin', '--config', str(ROOT / 'jacket.toml')],
                                                 input=text, capture_output=True, text=True, check=True, encoding='utf-8').stdout)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--module', action='append', choices=sorted(set(MODULES) - GL_PARTS))
    parser.add_argument('--aftermath-sdk', type=Path, help='an NVIDIA Nsight Aftermath SDK archive pinned in the manifest, or the folder it unpacks to; needed to generate nvidia_aftermath')
    parser.add_argument('--check', action='store_true', help='exit 1 when a committed file differs')
    parser.add_argument('--unpinned-sdk', type=Path, help='a macOS SDK folder that is not the pinned one, to iterate on a Mac without the pinned Xcode; the output says so and cannot be checked or committed')
    parser.add_argument('--unpinned-ios-sdk', type=Path, help='the same for an iPhoneOS SDK folder that is not the pinned one')
    parser.add_argument('--unpinned-ios-simulator-sdk', type=Path, help='the same for an iPhoneSimulator SDK folder, which the Intel simulator reads')
    parser.add_argument('--jaic', type=Path, help='jaic to run the generator with (default: the release build)')
    parser.add_argument('--formatter', type=Path, help="jaifmt to format with (default: the checkout's own)")
    args = parser.parse_args()
    if args.unpinned_ios_sdk:
        if args.check:
            sys.exit('--unpinned-ios-sdk output is for development only and cannot be checked against committed files')
        global UNPINNED_IOS_SDK
        UNPINNED_IOS_SDK = args.unpinned_ios_sdk.resolve()
    if args.unpinned_ios_simulator_sdk:
        if args.check:
            sys.exit('--unpinned-ios-simulator-sdk output is for development only and cannot be checked against committed files')
        global UNPINNED_IOS_SIMULATOR_SDK
        UNPINNED_IOS_SIMULATOR_SDK = args.unpinned_ios_simulator_sdk.resolve()
    if args.unpinned_sdk:
        if args.check:
            sys.exit('--unpinned-sdk output is for development only and cannot be checked against committed files')
        global UNPINNED_SDK
        UNPINNED_SDK = args.unpinned_sdk.resolve()
    jaic = require(args.jaic or cargo_binary('jaic', 'release'), 'build it with `just build --release`')
    jaifmt = require(args.formatter or jaifmt_path(), 'build it with `just fmt`')
    require_pinned_libclang()
    stale = []
    modules = args.module or [m for m in MODULES if m not in GL_PARTS]
    windows = windows_arguments() if (WINDOWS | WINDOWS_ONLY | MERGED | {'GL', 'SDL_syswm', 'mbedtls', 'Libc_windows', 'GL_Stdio_windows'}).intersection(modules) else []
    with tempfile.TemporaryDirectory() as scratch:
        for module in modules:
            if module == 'nvidia_aftermath' and not args.aftermath_sdk:
                print(f'{module}: skipped, the SDK is behind a login: pass it with --aftermath-sdk')
                continue
            if module in HOST_SDK and sys.platform != 'darwin':
                print(f'{module}: skipped, only a Mac can read the macOS SDK')
                continue
            if module == 'GL':
                text = generate_gl(jaic, jaifmt, Path(scratch), windows)
                out = ROOT / 'stdlib' / module / 'declarations.jai'
                if args.check:
                    if not out.is_file() or out.read_text(encoding="utf-8") != text:
                        stale.append(str(out.relative_to(ROOT)))
                else:
                    out.write_text(text, encoding="utf-8")
                    print('wrote ' + str(out.relative_to(ROOT)))
                continue
            # Each declarations file, the system it is for and its extra clang arguments. The host's
            # headers stand for every system but Windows: they agree on the sizes of C's types.
            outputs = [('declarations.jai', 'OS', [macos_target()] if module in HOST_SDK else [])]
            folder = FOLDERS.get(module, module)
            if module in TARGETS:
                folder, targets = TARGETS[module]
                outputs = [(name, 'OS', arguments) for name, arguments in targets]
            if module in WINDOWS_ONLY:
                outputs = [('declarations.jai', 'Operating_System_Tag.WINDOWS',
                            by_value_returns(windows) if module in BY_VALUE_RETURNS else windows)]
            if module == 'Windows':
                outputs = [(f'declarations/windows-{cpu}.jai', 'Operating_System_Tag.WINDOWS', windows_arguments(triple))
                           for cpu, triple in WINDOWS_CPUS.items()]
            sysroots = {}
            if module in LINUX_MODULES:
                folder = LINUX_MODULES[module]
                source = MANIFEST.pin('debian_sysroot')
                outputs = outputs if module in HOST_AND_LINUX and sys.platform == 'darwin' else []
                for cpu, (triple, multiarch, defines) in LINUX_CPUS.items():
                    root = debian_sysroot(source, cpu, multiarch)
                    outputs.append((f'declarations/linux-{cpu}.jai', 'Operating_System_Tag.LINUX',
                                    [f'--target={triple}', '-nostdlibinc', f'-isystem{root / "usr/include"}', *defines,
                                     *(SDL_LINUX_DEFINES if module == 'SDL' else [])]))
                    sysroots[f'declarations/linux-{cpu}.jai'] = root
            if module in LAYOUT_MODULES and module != 'SDL':
                # The headers name no WebAssembly C library, and nothing the layouts use comes from the C library headers
                # but `size_t` and the fixed-width integers, which the target gives: the 32-bit x86 ones stand in, as for WebGPU.
                multiarch = LINUX_CPUS['x86'][1]
                root = debian_sysroot(MANIFEST.pin('debian_sysroot'), 'x86', multiarch)
                for cpu in ('wasm32', 'wasm64'):
                    outputs.append((f'declarations/wasm-{cpu}.jai', 'OS', [f'--target={cpu}-unknown-unknown', '-nostdlibinc', f'-isystem{root / "usr/include"}',
                                                                          f'-isystem{root / "usr/include" / multiarch}']))
                    sysroots[f'declarations/wasm-{cpu}.jai'] = root
            if module == 'WebGPU':
                # The layout of the header's records follows the pointer width and that of `size_t`, so it is read
                # for each CPU the stdlib has a Linux file for, and for WebAssembly's 32-bit memory.
                source = MANIFEST.pin('debian_sysroot')
                outputs = []
                for cpu, (triple, multiarch, defines) in LINUX_CPUS.items():
                    root = debian_sysroot(source, cpu, multiarch)
                    outputs.append((f'generated-{cpu}.jai', 'OS', [f'--target={triple}', '-nostdlibinc', f'-isystem{root / "usr/include"}', *defines]))
                    sysroots[f'generated-{cpu}.jai'] = root
                # `math.h` (`NAN`) is the only C library header `webgpu.h` includes and nothing the layouts use comes
                # from it: the 32-bit x86 one stands in, since no WebAssembly C library is pinned.
                multiarch = LINUX_CPUS['x86'][1]
                root = debian_sysroot(source, 'x86', multiarch)
                outputs.append(('generated-wasm32.jai', 'OS', ['--target=wasm32-unknown-unknown', '-nostdlibinc', f'-isystem{root / "usr/include"}',
                                                               f'-isystem{root / "usr/include" / multiarch}']))
                sysroots['generated-wasm32.jai'] = root
            if module == 'evdev':
                folder = 'Gamepad'
                source = MANIFEST.pin('debian_sysroot')
                triple, multiarch, defines = LINUX_CPUS['x64']
                root = debian_sysroot(source, 'x64', multiarch)
                outputs = [('evdev.jai', 'Operating_System_Tag.LINUX',
                            [f'--target={triple}', '-nostdlibinc', f'-isystem{root / "usr/include"}', *defines])]
                sysroots['evdev.jai'] = root
            if module == 'Io_Uring':
                # The kernel's records are the same on every CPU; x64 stands for them, as for `Linux`.
                triple, multiarch, defines = LINUX_CPUS['x64']
                root = debian_sysroot(MANIFEST.pin('debian_sysroot'), 'x64', multiarch)
                outputs = [('bindings.jai', 'Operating_System_Tag.LINUX',
                            [f'--target={triple}', '-nostdlibinc', f'-isystem{root / "usr/include"}', *defines])]
                sysroots['bindings.jai'] = root
            if module == 'Linux':
                # The kernel records and constants are the same on every CPU the stdlib supports; x64 stands for them.
                source = MANIFEST.pin('debian_sysroot')
                triple, multiarch, defines = LINUX_CPUS['x64']
                root = debian_sysroot(source, 'x64', multiarch)
                outputs = [('declarations/linux.jai', 'Operating_System_Tag.LINUX',
                            [f'--target={triple}', '-nostdlibinc', f'-isystem{root / "usr/include"}', *defines])]
                sysroots['declarations/linux.jai'] = root
            if module == 'POSIX_ios':
                # The device and the arm64 simulator share the iPhoneOS headers; the Intel simulator's come from the iPhoneSimulator SDK.
                sysroots['declarations/ios-arm64.jai'] = ios_sdk()
                sysroots['declarations/ios-x64.jai'] = ios_sdk(simulator=True)
            if module in WASI_MODULES:
                # wasi-libc's headers, read for each pointer width: `size_t` and `ssize_t` follow it.
                include = CACHE / 'wasi_sysroot' / MANIFEST.pin('wasi_sysroot')['revision'] / 'include/wasm32-wasip1'
                folder = FOLDERS[module]
                outputs = [(f'{WASI_MODULES[module]}-{cpu}.jai', 'OS', [f'--target={cpu}-unknown-wasip1', '-nostdlibinc', f'-isystem{include}', *WASI_DEFINES])
                           for cpu in ('wasm32', 'wasm64')]
            if module in SYSTEM_PARTS:
                folder, system = SYSTEM_PARTS[module]
                name = f'declarations/{system}.jai'
                if system == 'linux':
                    outputs = []
                    for cpu, (triple, multiarch, defines) in LINUX_CPUS.items():
                        root = debian_sysroot(MANIFEST.pin('debian_sysroot'), cpu, multiarch)
                        outputs.append((f'declarations/linux-{cpu}.jai', 'Operating_System_Tag.LINUX',
                                        [f'--target={triple}', '-nostdlibinc', f'-isystem{root / "usr/include"}', *defines]))
                        sysroots[f'declarations/linux-{cpu}.jai'] = root
                elif system.startswith('android'):
                    outputs = []
                    for cpu, (triple, multiarch) in ANDROID_CPUS.items():
                        root = ndk_sysroot(MANIFEST.pin('android_ndk'), cpu, multiarch)
                        outputs.append((f'declarations/{system}-{cpu}.jai', 'Operating_System_Tag.LINUX',
                                        [f'--target={triple}', '-nostdlibinc', f'-isystem{root / "usr/include"}']))
                        sysroots[f'declarations/{system}-{cpu}.jai'] = root
                elif system == 'windows':
                    outputs = [(name, 'Operating_System_Tag.WINDOWS', windows)]
                elif system == 'wasm':
                    include = CACHE / 'wasi_sysroot' / MANIFEST.pin('wasi_sysroot')['revision'] / 'include/wasm32-wasip1'
                    outputs = [(f'declarations/wasm-{cpu}.jai', 'OS', [f'--target={cpu}-unknown-wasip1', '-nostdlibinc', f'-isystem{include}', *WASI_DEFINES])
                               for cpu in ('wasm32', 'wasm64')]
                else:
                    outputs = [(name, 'OS', [ios_target() if system == 'ios' else macos_target()])]
            if module == 'POSIX_android':
                folder = 'POSIX'
                source = MANIFEST.pin('android_ndk')
                outputs = []
                for cpu, (triple, multiarch) in ANDROID_CPUS.items():
                    root = ndk_sysroot(source, cpu, multiarch)
                    # The generator looks up libraries only for the OS tags that name an SDK folder; the target names the system.
                    outputs.append((f'declarations/android-{cpu}.jai', 'Operating_System_Tag.LINUX',
                                    [f'--target={triple}', '-nostdlibinc', f'-isystem{root / "usr/include"}']))
                    sysroots[f'declarations/android-{cpu}.jai'] = root
            if module == 'Wasm_Host':
                # Only fixed-width types cross into the host, so one reading stands for wasm32 and wasm64.
                outputs = [('declarations.jai', 'OS', ['--target=wasm32-unknown-unknown', '-ffreestanding'])]
            if module == 'SDL_syswm':
                # SDL_SysWMinfo holds the handles of the windowing system the header is read for: a file per system, and
                # for Linux one for every CPU, since the handles are as wide as a pointer.
                folder = 'SDL'
                source = MANIFEST.pin('debian_sysroot')
                outputs = [('declarations/syswm-macos.jai', 'OS', SYSWM_MACOS_ARGUMENTS),
                           ('declarations/syswm-windows.jai', 'Operating_System_Tag.WINDOWS',
                            [*windows, '-DSDL_VIDEO_DRIVER_WINDOWS'])]
                for cpu, (triple, multiarch, defines) in LINUX_CPUS.items():
                    root = debian_sysroot(source, cpu, multiarch)
                    outputs.append((f'declarations/syswm-linux-{cpu}.jai', 'Operating_System_Tag.LINUX',
                                    [f'--target={triple}', '-nostdlibinc', f'-isystem{root / "usr/include"}', *defines,
                                     '-DSDL_VIDEO_DRIVER_X11', *SDL_LINUX_DEFINES]))
                    sysroots[f'declarations/syswm-linux-{cpu}.jai'] = root
            if module == 'mbedtls':
                folder = 'internal/bindings/mbedtls'
                outputs = [('module.jai', 'OS', [macos_target()] if sys.platform == 'darwin' else [])]
            if module in ('mimalloc', 'rpmalloc2'):
                outputs = [('module.jai', 'OS', [])]
            if module == 'rpmalloc':
                folder = 'internal/bindings/rpmalloc-sdk'
                outputs = [('module.jai', 'OS', [])]
            if module in ANDROID_MODULES:
                folder = ANDROID_MODULES[module]
                source = MANIFEST.pin('android_ndk')
                triple, multiarch = ANDROID_CPUS['arm64']
                root = ndk_sysroot(source, 'arm64', multiarch)
                if module in ANDROID_LEVELS:
                    triple = f'{multiarch}{ANDROID_LEVELS[module]}'
                outputs = [('declarations.jai', 'Operating_System_Tag.LINUX',
                            [f'--target={triple}', '-nostdlibinc', f'-isystem{root / "usr/include"}'])]
                sysroots['declarations.jai'] = root
            if module in WASM_MODULES:
                wasm = MANIFEST.data['libraries'][WASM_MODULES[module]]['wasm']
                headers = [f'-isystem{WASM_SUPPORT / d}' for d in wasm.get('include', [])] + [f'-isystem{WASM_SUPPORT}']
                for cpu in ('wasm32', 'wasm64'):
                    outputs.append((f'declarations/wasm-{cpu}.jai', 'OS', [f'--target={cpu}-unknown-unknown', '-nostdlibinc',
                                                                         *headers, *(f'-D{d}' for d in wasm.get('defines', []))]))
            if module in WINDOWS:
                outputs.append(('declarations/windows.jai', 'Operating_System_Tag.WINDOWS',
                                msvc_arguments(windows) if module in MSVC_CXX else windows))
            if module in MERGED:
                texts, sources = {}, {}
                for system, (tag, clang_arguments, sysroot) in system_readings(module, windows).items():
                    found = []
                    texts[system] = generate(module, jaic, jaifmt, Path(scratch), tag, clang_arguments, None, sdk=sysroot,
                                             wrappers=found)
                    sources[system] = found[0]
                if os.environ.get('DEBUG_SYSTEMS'):
                    for system, body in texts.items():
                        Path(os.environ['DEBUG_SYSTEMS'], system + '.jai').write_text(body, encoding='utf-8')
                text = subprocess.run([str(jaifmt), '--stdin', '--config', str(ROOT / 'jacket.toml')],
                                      input=merge_systems.merge(texts), capture_output=True, text=True, check=True, encoding='utf-8').stdout
                wrappers = merge_systems.merge(sources, conditions=merge_systems.C_CONDITIONS)
                source = fetch(MANIFEST.pin('sdl3'), CACHE / 'sdl3')
                files = {ROOT / 'stdlib' / folder / 'declarations.jai': text, ROOT / WRAPPERS[module]: wrappers,
                         ROOT / 'stdlib' / folder / 'NOTICES.txt': sdl3_notices.header_notices(source),
                         ROOT / 'stdlib' / folder / 'THIRD-PARTY-NOTICES.txt': sdl3_notices.native_notices(source)}
                for out, content in files.items():
                    # Exact bytes, so a checkout that converts line endings is stale.
                    if args.check:
                        if not out.is_file() or out.read_bytes() != content.encode('utf-8'):
                            stale.append(str(out.relative_to(ROOT)))
                    else:
                        out.write_bytes(content.encode('utf-8'))
                        print('wrote ' + str(out.relative_to(ROOT)))
                continue
            def emit(files):
                for file, content in files.items():
                    # A file imports the parts of the Windows declarations that declare what it names, not all of them.
                    content = windows_imports.narrow(content)
                    if module == 'DirectSound':
                        content = directsound_public_shape(content)
                    if module == 'Io_Uring':
                        content = io_uring_enums(content)
                    if module in SYSTEM_PARTS:
                        content = without_unused_basic(content)
                    out = ROOT / 'stdlib' / folder / file
                    if args.check:
                        if not out.is_file() or out.read_text(encoding="utf-8") != content:
                            stale.append(str(out.relative_to(ROOT)))
                    else:
                        out.parent.mkdir(parents=True, exist_ok=True)
                        out.write_text(content, encoding="utf-8")
                        print('wrote ' + str(out.relative_to(ROOT)))

            def drop(names):
                for file in names:
                    out = ROOT / 'stdlib' / folder / file
                    if out.exists():
                        if args.check:
                            stale.append(str(out.relative_to(ROOT)) + ' (merged into another file)')
                        else:
                            out.unlink()
                            print('removed ' + str(out.relative_to(ROOT)))

            if module in PARTED:
                folder, namespace = parts_folder(module)
            # The readings that are written as one file once they are all made.
            produced = {}
            folded = module in CPU_MERGED or module in OS_MERGED
            loaded = {}
            math = math_names() if module in PARTED else set()
            for name, system, clang_arguments in outputs:
                parts = {}
                text = generate(module, jaic, jaifmt, Path(scratch), system, clang_arguments, args.aftermath_sdk,
                                sdk=sysroots.get(name), parts=parts)
                if module == 'mbedtls':
                    for reading, other_system, arguments, root in layout_readings(windows):
                        other = generate(module, jaic, jaifmt, Path(scratch), other_system, arguments, None, sdk=root)
                        if other != text:
                            difference = list(difflib.unified_diff(text.splitlines(), other.splitlines(), 'host', reading, lineterm='', n=0))
                            sys.exit(f'{module}: the headers read for {reading} give other declarations than the host\'s, so a layout '
                                     'depends on the system and each system needs a file of its own:\n' + '\n'.join(difference[:40]))
                if module == 'rpmalloc':
                    text = subprocess.run([str(jaifmt), '--stdin', '--config', str(ROOT / 'jacket.toml')],
                                          input=rpmalloc_profiles.sdk_module(text), capture_output=True, text=True,
                                          check=True, encoding='utf-8').stdout
                if module in PARTED:
                    target = name.rsplit('/', 1)[-1]
                    # Each part keeps from the module's preamble what it uses.
                    used = {part: part_imports.drop_unused_import(part_imports.drop_unused_private(content), 'Math', math)
                            for part, content in parts.items() if not part_imports.is_empty(content)}
                    present = part_imports.follow_interfaces(used)
                    if module == 'Windows':
                        present = part_imports.hoist_shared_enums(present, 'enums')
                        present = {part: content for part, content in present.items() if not part_imports.is_empty(content)}
                    present = part_imports.separate_enum_names(present)
                    imports = part_imports.dependencies(present, written_by_hand(present, module))
                    files = {f'{part}/declarations/{target}': subprocess.run(
                                 [str(jaifmt), '--stdin', '--config', str(ROOT / 'jacket.toml')],
                                 input=part_imports.add_imports(content, imports[part], folder, namespace), capture_output=True,
                                 text=True, check=True, encoding='utf-8').stdout
                             for part, content in present.items()}
                    for part in present:
                        loaded.setdefault(part, []).append(target)
                else:
                    files = {name: text, **{group_file(name, group): part for group, part in parts.items()}}
                if folded:
                    produced.update(files)
                else:
                    emit(files)
            if folded:
                if module in OS_MERGED:
                    merged, replaced = merge_systems.fold(produced, os_reading(OS_MERGED[module]), OS_ORDER, OS_CONDITIONS)
                else:
                    merged, replaced = merge_systems.fold(produced, cpu_reading, CPU_ORDER, CPU_CONDITIONS)
                alone = {name: text for name, text in produced.items() if name not in replaced}
                emit({**alone, **{name: format_text(jaifmt, text) for name, text in merged.items()}})
                drop(name for name in replaced if name not in merged)
            elif module in PARTED:
                emit({f'{part}/declarations/{PARTED[module]}.jai': target_loader(targets)
                      for part, targets in loaded.items()})
    if stale:
        sys.exit('Stale generated bindings:\n' + '\n'.join(stale))


if __name__ == '__main__':
    main()
