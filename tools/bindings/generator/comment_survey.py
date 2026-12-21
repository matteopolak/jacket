#!/usr/bin/env python3
"""Counts the comment styles of the C headers the bindings are generated from.

    python3 tools/bindings/generator/comment_survey.py [LIBRARY...]

Reads the headers `tools/bindings/sources.py fetch` put in `.work/bindings` (and the Debian sysroot for the POSIX
and Linux modules), splits each into its comments and prints, per library, how many comments there are and how many
of them use each style or tag. The catalogue in docs/tools/bindings-comments.md is read from this output.
"""

from __future__ import annotations

import re
import sys
from collections import Counter
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit.repo import ROOT

CACHE = ROOT / '.work/bindings'

# Library -> header globs below the cache.
LIBRARIES = {
    'SDL3': ['sdl3/*/include/SDL3/*.h'],
    'SDL2': ['sdl2-runtime-headers/*/include/SDL2/*.h'],
    'WebGPU': ['webgpu_headers/*/webgpu.h'],
    'Vulkan': ['vulkan_headers/*/include/vulkan/vulkan_core.h'],
    'X11': ['x11/*/include/X11/*.h', 'xorgproto/*/include/X11/*.h', 'xorgproto/*/include/X11/extensions/*.h'],
    'Curl': ['curl/*/include/curl/*.h'],
    'ImGui': ['imgui/*/imgui.h'],
    'GL': ['opengl_registry/*/api/GL/glcorearb.h', 'opengl_registry/*/api/GL/glext.h', 'libglvnd/*/include/GL/*.h'],
    'EGL': ['egl_registry/*/api/EGL/*.h'],
    'POSIX/Linux': ['debian_sysroot/x64/usr/include/*.h', 'debian_sysroot/x64/usr/include/sys/*.h',
                    'debian_sysroot/x64/usr/include/linux/*.h', 'debian_sysroot/x64/usr/include/bits/*.h'],
    'MinGW': ['mingw_w64/*/mingw-w64-headers/include/*.h', 'mingw_w64/*/mingw-w64-headers/crt/*.h'],
    'Raylib': ['raylib/*/src/raylib.h'],
    'FreeType': ['freetype/*/include/freetype/*.h'],
    'stb': ['stb/*/*.h'],
    'lz4': ['lz4/*/lib/lz4.h', 'lz4/*/lib/lz4hc.h', 'lz4/*/lib/lz4frame.h'],
    'meshoptimizer': ['meshoptimizer/*/src/meshoptimizer.h'],
    'MojoShader': ['mojoshader/*/mojoshader.h'],
    'rpmalloc': ['rpmalloc/*/rpmalloc/rpmalloc.h'],
    'libevdev': ['libevdev/*/libevdev/*.h'],
}

TOKEN = re.compile(r'''"(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*'|/\*.*?\*/|//[^\n]*(?:\n[ \t]*//[^\n]*)*''', re.S)

# Name -> pattern, each counted once per comment.
FEATURES = {
    'doxygen tag \\brief/@brief': r'[\\@]brief\b',
    'doxygen tag param': r'[\\@]param\b',
    'param direction [in]/[out]': r'[\\@]param\s*\[\s*(?:in|out|in,\s*out)\s*\]',
    'doxygen tag return(s)': r'[\\@]returns?\b',
    'doxygen tag retval': r'[\\@]retval\b',
    'doxygen tag sa/see': r'[\\@](?:sa|see)\b',
    'doxygen tag note': r'[\\@]note\b',
    'doxygen tag warning': r'[\\@]warning\b',
    'doxygen tag since': r'[\\@]since\b',
    'doxygen tag deprecated': r'[\\@]deprecated\b',
    'doxygen tag threadsafety': r'[\\@]threadsafety\b',
    'doxygen tag code/endcode': r'[\\@]code\b',
    'doxygen tag verbatim': r'[\\@]verbatim\b',
    'doxygen tag details': r'[\\@]details\b',
    'doxygen tag defgroup/addtogroup/ingroup': r'[\\@](?:defgroup|addtogroup|ingroup|name|\{|\})',
    'doxygen tag file/author/copyright': r'[\\@](?:file|author|copyright|version|date)\b',
    'doxygen tag typedef/struct/enum/fn/def': r'[\\@](?:typedef|struct|enum|fn|def|var|union|class)\b',
    'doxygen inline \\c \\p \\a \\b \\e \\em': r'[\\@](?:c|p|a|b|e|em)\s+\S',
    'doxygen \\ref': r'[\\@]ref\b',
    'doxygen \\li/\\arg lists': r'[\\@](?:li|arg)\b',
    'doxygen \\todo/\\bug/\\attention/\\remark': r'[\\@](?:todo|bug|attention|remarks?|pre|post)\b',
    'doxygen \\cond/\\if': r'[\\@](?:cond|endcond|if|endif)\b',
    'doxygen \\par/\\paragraph': r'[\\@]par\b',
    'doxygen \\n / \\\\ / \\< escapes': r'\\(?:n\b|\\|<|>|&|#|%|@)',
    'doxygen \\throws/\\exception': r'[\\@](?:throws?|exception)\b',
    'doxygen \\copydoc/\\copydetails/\\sa-like links': r'[\\@](?:copydoc|copydetails|link|endlink)\b',
    'doxygen \\image/\\dot/\\msc': r'[\\@](?:image|dot|msc|startuml)\b',
    'doxygen other \\tag (any)': r'(?<![\w\\])[\\@][a-zA-Z]+\b',
    'HTML <b>/<i>/<em>/<strong>/<tt>/<code>': r'</?(?:b|i|em|strong|tt|code|u)>',
    'HTML <br>/<p>': r'<\s*(?:br|p)\s*/?>',
    'HTML <ul>/<ol>/<li>': r'</?(?:ul|ol|li)>',
    'HTML <pre>/<table>/<a href>': r'<\s*(?:pre|table|a\s+href)\b',
    'markdown backticks': r'`[^`\n]+`',
    'markdown fenced code': r'^\s*(?:\*\s*)?```',
    'markdown bullet list': r'^\s*(?:\*\s+)?[-+]\s+\S',
    'markdown numbered list': r'^\s*(?:\*\s*)?\d+[.)]\s+\S',
    'markdown heading': r'^\s*(?:\*\s*)?#{1,6}\s+\S',
    'markdown link [t](u)': r'\[[^\]\n]+\]\([^)\n]+\)',
    'markdown emphasis **x**': r'(?<![/\*])\*\*[^*\n/]+\*\*(?![/\*])',
    'bare URL': r'https?://\S+',
    'license/copyright text': r'(?i)copyright|permission is hereby granted|licen[sc]e|all rights reserved|warranty',
    'banner/separator line': r'^\s*(?:/\*|//|\*)?\s*[-=_~#*+]{4,}\s*(?:\*/)?\s*$',
    'indented code (4+ spaces)': r'^\s*(?:\*|//|///)?\s{5,}\S',
    'commented-out code': r'^\s*(?://+|\*)\s*(?:#\s*(?:define|include|if|ifdef)|[A-Za-z_][\w \t\*]*\([^()]*\)\s*;|[A-Za-z_]\w*\s*=\s*[^=].*;)\s*$',
    'version/availability note': r'(?i)(?:available|introduced|added|new|deprecated|since|requires?)\s+(?:in|since|from|as of)?\s*(?:version\s*)?(?:SDL|OpenGL|GL|Vulkan|VK|libX11|X11|curl|libcurl|v)?\s*\d+\.\d+|OpenGL \d\.\d|GLX \d\.\d|libcurl \d|since\s+\d',
    'extension/guard note (VK_/GL_/EGL_)': r'(?i)\b(?:VK|GL|EGL|WGL|GLX)_[A-Z0-9_]+ is a preprocessor guard|Provided by (?:VK|GL)_|requires\s+(?:VK|GL)_',
    'spec-style "must"/"valid usage"': r'(?i)\bmust\b.*\bbe\b|valid usage',
    'wiki-style heading "## "': r'^\s*(?:\*\s*)?##\s',
    'trailing-member marker': r'^\s*(?:///<|//!<|/\*\*<|/\*!<)',
}

KINDS = {
    '///< //!< /**< /*!< (trailing member)': re.compile(r'^(?:///<|//!<|/\*\*<|/\*!<)'),
    '/** */ (javadoc block)': re.compile(r'^/\*\*(?!/)'),
    '/*! */ (qt block)': re.compile(r'^/\*!'),
    '/* */ (plain block)': re.compile(r'^/\*(?![*!])'),
    '/// (line doc)': re.compile(r'^///(?!<)'),
    '//! (line doc)': re.compile(r'^//!(?!<)'),
    '// (plain line)': re.compile(r'^//(?![/!])'),
}


def headers(patterns: list[str]) -> list[Path]:
    return sorted({path for pattern in patterns for path in CACHE.glob(pattern) if path.is_file()})


def comments(text: str) -> list[str]:
    return [m.group(0) for m in TOKEN.finditer(text) if m.group(0).startswith(('/*', '//'))]


def survey(name: str, files: list[Path]) -> None:
    kinds, features, total, star_columns, lines = Counter(), Counter(), 0, 0, 0
    compiled = {key: re.compile(pattern, re.M) for key, pattern in FEATURES.items()}
    for path in files:
        for comment in comments(path.read_text(errors='replace', encoding='utf-8')):
            total += 1
            lines += comment.count('\n') + 1
            for kind, pattern in KINDS.items():
                if pattern.match(comment):
                    kinds[kind] += 1
                    break
            body = comment.splitlines()
            if comment.startswith('/*') and len(body) > 2 and sum(1 for line in body[1:-1] if line.lstrip().startswith('*')) > len(body[1:-1]) / 2:
                star_columns += 1
            opened = re.sub(r'^/\*+|\*+/$', '', comment)
            for key, pattern in compiled.items():
                if pattern.search(opened):
                    features[key] += 1
    print(f'## {name}: {len(files)} headers, {total} comments, {lines} comment lines')
    for kind, count in kinds.most_common():
        print(f'  {count:7d}  {kind}')
    print(f'  {star_columns:7d}  block with a leading * column')
    for key, count in features.most_common():
        print(f'  {count:7d}  {key}')
    print()


def main() -> None:
    wanted = sys.argv[1:] or list(LIBRARIES)
    for name in wanted:
        files = headers(LIBRARIES[name])
        if not files:
            print(f'## {name}: no headers in the cache\n')
            continue
        survey(name, files)


if __name__ == '__main__':
    main()
