"""One native domain inventory for generated imports and real C compilation.

Every combination of the build options names a native library, and foreign library and symbol
names are string literals, so each profile costs one block in the generated Jai modules. Only
the profiles listed in ci-rpmalloc-profiles.json are built and bound; any other combination is a
compile-time error in the modules.
"""

import json
from itertools import product
from pathlib import Path

from binding_providers.config import RPMALLOC_SDK_BUILD_OPTIONS

SUPPORTED = json.loads(Path(__file__).with_name("ci-rpmalloc-profiles.json").read_text(encoding="utf-8"))["sdk_profiles"]

_COMBINATIONS = []
for raw, public_heaps in ((False, True), (True, False), (True, True)):
    for statistics in (True, False):
        for global_cache, thread_cache, assertions, validation, adaptive in product(
            (True, False), repeat=5
        ):
            # Statistics already supplies identical current/high native
            # accounting. Only the statistics-off layout needs a new domain.
            if adaptive and (statistics or not thread_cache):
                continue
            suffix = (("_raw" if public_heaps else "_raw_base") if raw else "") + (
                "" if statistics else "_nostats"
            )
            suffix += "" if global_cache else "_no_global_cache"
            suffix += "" if thread_cache else "_no_thread_cache"
            suffix += "" if assertions else "_no_asserts"
            suffix += "" if validation else "_no_validate_args"
            suffix += "_adaptive" if adaptive else ""
            prefix = "binding_rpmalloc" + suffix + "_"
            condition = (
                "RAW && " + ("PUBLIC_HEAPS" if public_heaps else "!PUBLIC_HEAPS")
                if raw
                else "!RAW"
            )
            condition += " && " + ("STATISTICS" if statistics else "!STATISTICS")
            condition += " && " + ("GLOBAL_CACHE" if global_cache else "!GLOBAL_CACHE")
            condition += " && " + ("THREAD_CACHE" if thread_cache else "!THREAD_CACHE")
            condition += " && " + ("ASSERTS" if assertions else "!ASSERTS")
            condition += " && " + ("VALIDATE_ARGS" if validation else "!VALIDATE_ARGS")
            condition += " && " + ("ADAPTIVE" if adaptive else "!ADAPTIVE")
            _COMBINATIONS.append(
                dict(
                    raw=raw,
                    public_heaps=public_heaps,
                    statistics=statistics,
                    global_cache=global_cache,
                    thread_cache=thread_cache,
                    assertions=assertions,
                    validation=validation,
                    condition=condition,
                    adaptive=adaptive,
                    sdk="binding_rpmalloc_sdk" + suffix,
                    callbacks="binding_rpmalloc_callbacks" + suffix,
                    symbol_prefix=prefix if suffix else "",
                    facade_prefix=prefix + "facade_",
                    callback_prefix=prefix,
                    options=dict(
                        RPMALLOC_SDK_BUILD_OPTIONS,
                        ENABLE_STATISTICS=int(statistics),
                        ENABLE_GLOBAL_CACHE=int(global_cache),
                        ENABLE_THREAD_CACHE=int(thread_cache),
                        ENABLE_ASSERTS=int(assertions),
                        ENABLE_VALIDATE_ARGS=int(validation),
                        ENABLE_ADAPTIVE_THREAD_CACHE=int(adaptive),
                        BINDING_RPMALLOC_RAW=int(raw),
                        BINDING_RPMALLOC_PUBLIC_HEAPS=int(public_heaps),
                    ),
                )
            )


PROFILES = [p for p in _COMBINATIONS if p["sdk"] in SUPPORTED]
assert len(PROFILES) == len(SUPPORTED), "ci-rpmalloc-profiles.json names an unknown profile"


def select_blocks(render):
    """One `#if` per built profile, closed by an error for the combinations without a library."""
    chain = " else ".join(
        "#if " + p["condition"] + " {\n" + render(p) + "\n}" for p in PROFILES
    )
    message = (
        "these rpmalloc options select a native profile that is not built; "
        "see tools/binding_providers/ci-rpmalloc-profiles.json"
    )
    return chain + ' else {\n#assert false, "' + message + '";\n}\n'


def parameters():
    return "#module_parameters (STATISTICS := true, RAW := false, PUBLIC_HEAPS := true, GLOBAL_CACHE := true, THREAD_CACHE := true, ASSERTS := true, VALIDATE_ARGS := true, ADAPTIVE := false)();\n"


HEAP_SIGNATURES = (
    ("scope_enter", "(domain: *void, scope: *void)"),
    ("scope_leave", "(scope: *void)"),
    ("domain_create", "() -> *void"),
    ("domain_destroy", "(domain: *void)"),
    ("domain_prepare_thread", "(domain: *void) -> s32"),
    ("select_domain", "(domain: *void) -> *void"),
    ("restore_domain", "(previous: *void)"),
    (
        "configure_live",
        "(provider: #type (huge: s32, bytes: **u8, length: *u64) #c_call) -> s32",
    ),
    ("name_copy", "(huge: u32) -> *u8"),
    ("default_map", "(size: u64, offset: *u64) -> *void"),
    ("default_unmap", "(address: *void, size: u64, offset: u64, full: u64)"),
    ("default_error", "(message: *u8)"),
    ("configure_policy", "(policy: u32) -> s32"),
    (
        "configure_dimensions",
        "(heaps: u64, map_count: u64, cache_multiplier: u64) -> s32",
    ),
    ("build_flags", "() -> u32"),
    ("enter", "(domain: *void) -> *void"),
    ("leave", "(previous: *void)"),
    ("pause", "() -> u32"),
    ("resume", "(depth: u32)"),
    ("reset", "()"),
    ("install", "(advice: u32)"),
    ("thread_mutation", "() -> *void"),
    ("end_mutation", "(token: *void)"),
    ("thread_finalized", "(token: *void)"),
    ("require_quiescent", "()"),
    ("valid_request", "(size: u64, alignment: u64) -> s32"),
    ("free_any", "(memory: *void)"),
    ("native_heap", "(heap: *void) -> *Rpmalloc_Sdk.rpmalloc_heap_t"),
    ("layout_size", "(index: u32) -> u64"),
    ("layout_offset", "(index: u32) -> u64"),
    ("layout_width", "(index: u32) -> u64"),
    ("acquire", "() -> *void"),
    ("current", "() -> *void"),
    ("release", "(heap: *void)"),
    ("alloc", "(heap: *void, alignment: u64, size: u64) -> *void"),
    ("calloc", "(heap: *void, alignment: u64, num: u64, size: u64) -> *void"),
    (
        "realloc",
        "(heap: *void, memory: *void, alignment: u64, size: u64, flags: u32) -> *void",
    ),
    ("free", "(heap: *void, memory: *void)"),
    ("free_all", "(heap: *void)"),
    ("set_current", "(heap: *void)"),
    ("contains", "(heap: *void, memory: *void, span: *void) -> s32"),
)
SNAPSHOT_SIGNATURES = (
    ("snapshot_create", "() -> *void"),
    ("snapshot_release", "(snapshot: *void)"),
    ("snapshot_count", "(snapshot: *void) -> u64"),
    ("snapshot_header", "(snapshot: *void, heap: u64, field: u32) -> u64"),
    ("snapshot_counters", "(snapshot: *void, heap: u64, family: u32) -> *s32"),
    ("snapshot_global", "(snapshot: *void) -> *Rpmalloc_Sdk.rpmalloc_global_statistics_t"),
)


def heap_module():
    code = (
        "// Generated private typed SDK ownership boundary; public records never reach C SDK calls.\n"
        + parameters()
    )
    code += select_blocks(
        lambda p: "\n".join(
            name
            + " :: "
            + signature
            + ' #foreign sdk "'
            + p["facade_prefix"]
            + name
            + '";'
            for name, signature in HEAP_SIGNATURES
            + (SNAPSHOT_SIGNATURES if p["statistics"] else ())
        )
    )
    code += (
        "#scope_file\n#if OS == .WINDOWS {\n// Large-page support in the native allocator uses the security API.\n"
        'link_advapi32 :: #library,system,link_always "advapi32"; @native(external)\n}\n\n'
    )
    code += 'Rpmalloc_Sdk :: #import "internal/bindings/rpmalloc-sdk"(STATISTICS = STATISTICS, RAW = RAW, PUBLIC_HEAPS = PUBLIC_HEAPS, GLOBAL_CACHE = GLOBAL_CACHE, THREAD_CACHE = THREAD_CACHE, ASSERTS = ASSERTS, VALIDATE_ARGS = VALIDATE_ARGS, ADAPTIVE = ADAPTIVE);\n'
    return code + select_blocks(lambda p: 'sdk :: #library,system "' + p["sdk"] + '";')


def callbacks_module():
    code = (
        "// Generated private callback ABI; matching native profile owns the SDK instance.\n"
        + parameters()
    )
    code += 'Rpmalloc_Sdk :: #import "internal/bindings/rpmalloc-sdk"(STATISTICS = STATISTICS, RAW = RAW, PUBLIC_HEAPS = PUBLIC_HEAPS, GLOBAL_CACHE = GLOBAL_CACHE, THREAD_CACHE = THREAD_CACHE, ASSERTS = ASSERTS, VALIDATE_ARGS = VALIDATE_ARGS, ADAPTIVE = ADAPTIVE);\n'
    code += select_blocks(
        lambda p: 'initialize :: (config: *Rpmalloc_Sdk.rpmalloc_config_t, name: *u8, name_length: u64, huge_name: *u8, huge_name_length: u64) -> s32 #foreign bridge "'
        + p["callback_prefix"]
        + 'initialize";\n'
        'finalize :: () #foreign bridge "' + p["callback_prefix"] + 'finalize";'
    )
    return (
        code
        + "#scope_file\n"
        + select_blocks(lambda p: 'bridge :: #library,system "' + p["callbacks"] + '";')
    )


def c_definitions(profile, functions):
    definitions = [
        "-D" + key + "=" + str(value) for key, value in profile["options"].items()
    ]
    definitions += ["-DBINDING_RPMALLOC_FACADE_PREFIX=" + profile["facade_prefix"]]
    if profile["symbol_prefix"]:
        definitions += [
            "-D" + f["name"] + "=" + profile["symbol_prefix"] + f["name"]
            for f in functions
        ]
    definitions += [
        "-Dbinding_rpmalloc_initialize=" + profile["callback_prefix"] + "initialize",
        "-Dbinding_rpmalloc_finalize=" + profile["callback_prefix"] + "finalize",
    ]
    return definitions


# The function `rpmalloc.c` exports that `rpmalloc.h` does not declare.
SOURCE_ONLY_FUNCTIONS = (("rpmalloc_set_main_thread", "() -> void #c_call"),)


def sdk_module(generated):
    """The `rpmalloc-sdk` module from the declarations Bindings_Generator wrote for `rpmalloc.h`.

    The types and constants stay as written. Each function is bound once per built profile, to the library and
    the symbol name that profile gives it. The generated documentation comments stay on the types only.
    """
    lines = generated.split("\n")
    start = lines.index("#scope_export") + 1
    end = next(i for i in range(start, len(lines)) if lines[i].startswith("#scope_file"))
    head = [line for line in lines[: lines.index("#scope_file")] if line.startswith("//")]
    declarations, comments, functions = [], [], []
    for line in lines[start:end]:
        if line.startswith("//"):
            comments.append(line)
        elif line.endswith(" #foreign sdk;"):
            name, signature = line.split(" :: ", 1)
            functions.append((name, signature.removesuffix(" #foreign sdk;")))
            comments = []
        else:
            declarations += comments + [line]
            comments = []
    functions += list(SOURCE_ONLY_FUNCTIONS)
    while declarations and not declarations[-1]:
        declarations.pop()
    code = parameters() + "\n".join(head) + "\n"
    code += "// Opaque native heaps never alias the public Jai heap records.\n"
    code += '#assert size_of(*void) == 8, "The private rpmalloc SDK backend requires the verified 64-bit C ABI";\n\n'
    code += "\n".join(declarations) + "\n\n"
    code += select_blocks(
        lambda p: "\n".join(
            f'    {name} :: {signature} #foreign sdk'
            + (f' "{p["symbol_prefix"]}{name}"' if p["symbol_prefix"] else "")
            + ";"
            for name, signature in functions
        )
    )
    code += "\n#scope_file\n"
    code += select_blocks(lambda p: '    sdk :: #library,system "' + p["sdk"] + '";')
    return code + "\n" + "\n".join(lines[end + 1 :])
