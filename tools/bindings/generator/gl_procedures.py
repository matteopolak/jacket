"""Assemble stdlib/GL/declarations.jai from the generator's output for the OpenGL headers.

The generator binds gl.h (with the registry's glext.h) as plain foreign declarations. The GL module instead
keeps every procedure the platform library does not export in one struct, `GL_Procedures`, which `gl_load` fills
through `type_info`. This step moves the procedures into that struct, adds the version and extension flags the
loader reads, and leaves the types and constants where the generator put them.

A procedure is linked directly when the header gives it no `PFN...PROC` type and no section of glext.h (OpenGL 1.2
and later, extensions) declares it: those are the functions every platform's OpenGL library exports (OpenGL 1.0
and 1.1; Windows' opengl32 exports nothing newer). Every other procedure is loaded.
"""

import re

import merge_systems

# The extensions the default `GL_Procedures` carries besides the OpenGL versions; `ENABLE_ALL_EXTENSIONS` adds
# every one the headers declare.
CORE_EXTENSIONS = [
    'GL_ARB_direct_state_access', 'GL_ARB_parallel_shader_compile', 'GL_ARB_sampler_objects',
    'GL_ARB_seamless_cube_map', 'GL_ARB_shader_viewport_layer_array', 'GL_ARB_texture_storage',
    'GL_ARB_vertex_attrib_binding', 'GL_AMD_vertex_shader_viewport_index', 'GL_EXT_debug_label',
    'GL_EXT_debug_marker', 'GL_EXT_texture_compression_latc', 'GL_EXT_texture_compression_rgtc',
    'GL_EXT_texture_compression_s3tc', 'GL_EXT_texture_filter_anisotropic', 'GL_EXT_texture_sRGB',
    'GL_ARB_debug_output', 'GL_AMD_debug_output', 'GL_KHR_debug', 'GL_NV_depth_buffer_float', 'GL_S3_s3tc',
    'WGL_ARB_create_context', 'WGL_ARB_create_context_no_error', 'WGL_ARB_create_context_profile',
    'WGL_ARB_create_context_robustness', 'WGL_ARB_framebuffer_sRGB', 'WGL_ARB_multisample',
    'WGL_ARB_pixel_format', 'WGL_ARB_pixel_format_float', 'WGL_EXT_extensions_string',
    'WGL_EXT_swap_control', 'WGL_EXT_swap_control_tear',
    'GLX_EXT_swap_control', 'GLX_SGI_swap_control', 'GLX_MESA_swap_control',
]

GUARD = re.compile(r'^#ifndef ((?:GL|WGL|GLX)_\w+)\s*$')
DEFINE = re.compile(r'^#define (\w+) 1\s*$')
PROTOTYPE = re.compile(r'^(?!typedef)[A-Za-z][^#;(]*?\b((?:wgl|glX|gl)[A-Z]\w*)\s*\(')
PROCEDURE = re.compile(r'^(\w+) :: (\(.*\)(?: -> [^#;]*?)?) #c_call #foreign \w+(?: "\w+")?;$')
BOOLEAN = re.compile(r'^GL_(TRUE|FALSE) :: \w+;$')
VERSION = re.compile(r'^GL_VERSION_(\d+)_(\d+)$')


def sections(text):
    """The sections `text` declares, in order, and the section of each prototype.

    A section is an `#ifndef NAME` followed by `#define NAME 1`; a prototype belongs to the section it is in.
    """
    names, owner, current = [], {}, None
    lines = text.splitlines()
    for number, line in enumerate(lines):
        guard = GUARD.match(line)
        following = DEFINE.match(lines[number + 1]) if number + 1 < len(lines) else None
        if guard and following and following.group(1) == guard.group(1):
            current = guard.group(1)
            if current not in names:
                names.append(current)
            continue
        if current and line.startswith('#endif') and current in line:
            current = None
            continue
        match = PROTOTYPE.match(line)
        if match and current:
            owner[match.group(1)] = current
    return names, owner


def procedures(raw):
    """The procedures in the generator's output as {name: signature}, in order, and the other lines."""
    found, rest = {}, []
    for line in raw.splitlines():
        match = PROCEDURE.match(line)
        if match:
            found[match.group(1)] = match.group(2)
        else:
            rest.append(line)
    return found, rest


def members(found, linked):
    """The struct members for the procedures in `found`: linked ones stay foreign, the rest are loaded."""
    return [f'{name} :: {signature} #c_call #foreign gl_lib;' if name in linked else f'{name}: {signature} #c_call;'
            for name, signature in found.items()]


def platform(system, flags, procs):
    if not flags and not procs:
        return []
    return [f'#if OS == .{system} {{', *[f'{flag}: bool;' for flag in flags], *procs, '}']


def struct(everything, versions, flags, procs, extra):
    """One `GL_Procedures` struct, for the default module or for `ENABLE_ALL_EXTENSIONS`."""
    body = ['gl_version_major: s32;', 'gl_version_minor: s32;', *[f'{flag}: bool;' for flag in versions + flags],
            *procs, *extra]
    return ('#if ' + ('' if everything else '!') + 'ENABLE_ALL_EXTENSIONS {\n'
            '// The loaded GL function pointers, one member per function, plus `gl_version_major`, `gl_version_minor`\n'
            '// and a `bool` per core version and extension saying whether it is available. The module\'s global `gl`\n'
            '// is one of these; [gl_load] fills it.\n'
            'GL_Procedures :: struct #type_info_procedures_are_void_pointers #type_info_no_size_complaint {\n'
            + '\n'.join(body) + '\n}\n}\n')


def declarations(raw, raw_macos, wgl, glx, headers):
    """The body of the declarations file for the generator output `raw` for gl.h, `wgl` for wglext.h and `glx`
    for glx.h, of which only the procedures glxext.h declares are kept. `raw_macos` is gl.h read for macOS, where
    glext.h declares `GLhandleARB` as a pointer: what differs there is written for each.

    `headers` maps `gl`, `glext`, `wglext` and `glxext` to each header's text.
    """
    gl_names, gl_owner = sections(headers['gl'] + '\n' + headers['glext'])
    wgl_names, wgl_owner = sections(headers['wglext'])
    glx_names, glx_owner = sections(headers['glxext'])
    glx_names = [n for n in glx_names if not n.startswith('GLX_VERSION_')]
    gl_procs, gl_rest = procedures(raw)
    gl_rest = merge_systems.merge({'macos': '\n'.join(procedures(raw_macos)[1]), 'other': '\n'.join(gl_rest)},
                                  ['macos', 'other'], {'macos': 'OS == .MACOS', 'other': 'OS != .MACOS'}).splitlines()
    wgl_procs, wgl_rest = procedures(wgl)
    glx_procs = {name: sig for name, sig in procedures(glx)[0].items() if name in glx_owner and not glx_owner[name].startswith('GLX_VERSION_')}
    pfn = {m.group(1).upper() for m in re.finditer(r'^PFN(\w+)PROC :: #type', raw, re.M)}
    linked = {name for name in gl_procs if name.upper() not in pfn and name not in gl_owner}

    def clean(lines, guards):
        """The lines without the section flags the header defines as macros and without the `PFN` types.

        `GL_TRUE` and `GL_FALSE` are written as booleans, since `GLboolean` is one.
        """
        lines = [BOOLEAN.sub(lambda m: f'GL_{m.group(1)} :: {m.group(1).lower()};', line) for line in lines]
        kept = [line for line in lines
                if not re.match(r'^PFN\w+PROC :: #type', line)
                and not (re.match(r'^\w+ :: 1;$', line) and line.split()[0] in guards)]
        # A comment that links a flag, which is a member of the struct now, names it in code.
        flags = {line.split()[0] for line in lines if re.match(r'^\w+ :: 1;$', line) and line.split()[0] in guards}
        return [re.sub(r'\[(\w+)\]', lambda m: f'`{m.group(1)}`' if m.group(1) in flags else m.group(0), line)
                if line.lstrip().startswith('//') else line for line in kept]

    top = clean(gl_rest, set(gl_names))
    wgl_top = clean(wgl_rest, set(wgl_names))
    versions = [n for n in gl_names if VERSION.match(n)]

    def variant(everything):
        def wanted(section):
            return everything or section in CORE_EXTENSIONS

        def gl_accepts(name):
            section = gl_owner.get(name)
            return everything or section is None or bool(VERSION.match(section)) or section in CORE_EXTENSIONS

        flags = [n for n in gl_names if not VERSION.match(n) and wanted(n)]
        extra = platform('WINDOWS', [n for n in wgl_names if wanted(n)],
                         members({n: s for n, s in wgl_procs.items() if wanted(wgl_owner.get(n))}, set()))
        extra += platform('LINUX', [n for n in glx_names if wanted(n)],
                          members({n: s for n, s in glx_procs.items() if wanted(glx_owner.get(n))}, set()))
        chosen = {n: s for n, s in gl_procs.items() if gl_accepts(n)}
        return struct(everything, versions, flags, members(chosen, linked), extra)

    return ('\n'.join(top) + '\n#scope_export\n#if OS == .WINDOWS {\n' + '\n'.join(wgl_top)
            + '\n}\n#scope_export\n' + variant(True) + variant(False) + '\n#if ENABLE_ALL_EXTENSIONS {\nusing gl: GL_Procedures;\n}\n'
            '#if !ENABLE_ALL_EXTENSIONS {\nusing gl: GL_Procedures;\n}\n')
