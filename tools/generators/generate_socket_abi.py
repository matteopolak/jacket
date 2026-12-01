#!/usr/bin/env python3
"""Materialize the native Socket declarations of docs/specs/stdlib/modules/socket.md.

Each target OS gets one file, stdlib/internal/net/socket-abi-<os>.jai, that the Socket module
loads straight into its own scope, so the declarations are the public names. Authored helpers
(field accessors, ancillary-data macros, the FD_* wrappers) are never emitted; they live in the
hand-written socket-*.jai files next to the generated ones.
"""

from collections import defaultdict
import re

from generators.jai_codegen import emit_generated, generator_parser
from native.provided_libs import EXTERNAL
from native_bindings.spec import parse_spec, split_notes
from toolkit.repo import ROOT

OSES = ["macos", "linux", "android", "windows"]

OUTPUTS = [
    "stdlib/internal/net/socket-abi-android.jai",
    "stdlib/internal/net/socket-abi-linux.jai",
    "stdlib/internal/net/socket-abi-macos.jai",
    "stdlib/internal/net/socket-abi-windows.jai",
]
FORMATTED = True


def condition(text):
    return text.replace("else branch", "OS != .WINDOWS")


def route(guard):
    """The target file of a spec condition, and the condition left to test inside that file."""
    simple = re.fullmatch(r"OS == \.(\w+)", guard)
    if simple:
        return simple[1].lower(), ""
    if guard == "CPU == .X64 && OS == .MACOS":
        return "macos", "CPU == .X64"
    if guard == "OS != .WINDOWS && OS == .MACOS":
        # The only such entry is the other half of the x64-only `select$1050` spelling.
        return "macos", "CPU != .X64"
    raise RuntimeError(f"no target file for condition {guard!r}")


# The spec records the 64-bit Linux layouts. These C types are as wide as `long`, so on the 32-bit
# CPUs they are four bytes; the generated Linux file spells them with the POSIX binding's
# per-CPU `size_t` and `ssize_t`. Each rule must match, so a spec change fails here.
LINUX_WORD_SIZED = [
    (r"\b(cmsg_len|msg_iovlen|msg_controllen|mem_start|mem_end|__ss_align):(\s+)u64;", r"\1:\2size_t;"),
    (r"\b(__n|__buflen): u64\b", r"\1: size_t"),
    (r"\) -> s64 #foreign libc;", ") -> ssize_t #foreign libc;"),
    (r"__ss_padding:(\s+)\[118\] u8;", r"__ss_padding:\1[128 - 2 - size_of(size_t)] u8;"),
    (r"fds_bits:(\s+)\[16\] __fd_mask;", r"fds_bits:\1[1024 / (8 * size_of(__fd_mask))] __fd_mask;"),
    (r"__fd_mask :: s64;", "__fd_mask :: ssize_t;"),
]


# powerpc64 numbers these socket options differently from every other Linux CPU. The spec records
# the common numbers; the generated file picks powerpc64's by CPU.
LINUX_POWERPC64_OPTIONS = {
    "SO_PASSCRED": (16, 20),
    "SO_PEERCRED": (17, 21),
    "SO_RCVLOWAT": (18, 16),
    "SO_SNDLOWAT": (19, 17),
    "SO_RCVTIMEO_OLD": (20, 18),
    "SO_SNDTIMEO_OLD": (21, 19),
}


def linux_word_sized(code):
    for pattern, replacement in LINUX_WORD_SIZED:
        code, count = re.subn(pattern, replacement, code)
        if not count:
            raise RuntimeError(f"the Linux socket spec no longer matches {pattern!r}")
    for name, (common, powerpc64) in LINUX_POWERPC64_OPTIONS.items():
        code, count = re.subn(
            rf"^{name} :: {common};$",
            f"#if ARCHITECTURE == .POWERPC64 {{\n    {name} :: {powerpc64};\n}} else {{\n    {name} :: {common};\n}}",
            code,
            flags=re.M,
        )
        if count != 1:
            raise RuntimeError(f"the Linux socket spec no longer declares {name} :: {common};")
    return code


def guarded(code, guard):
    return f"#if {guard} {{\n{code}\n}}\n" if guard else code + "\n"


def declaration_group(declaration):
    """Our organization: layout types, ABI calls, mutable data, then constants.

    Stable sorting retains source order within a same-named overload family.
    Aggregate bodies and enum numbering are never rearranged.
    """
    code = declaration.code
    if re.search(r"::\s*(?:struct|union|enum(?:_flags)?|#type)(?:\s|$|,)", code):
        group = 0
    elif "#foreign" in code or "#elsewhere" in code:
        group = 1
    elif re.match(r"^\w+\s*:(?!:)", code):
        group = 2
    else:
        group = 3
    return group, declaration.name.casefold(), declaration.name


def main():
    args = generator_parser(__doc__).parse_args()
    page = ROOT / "docs/specs/stdlib/modules/socket.md"
    spec = parse_spec(page.read_text())
    shapes = defaultdict(list)
    for shape in spec.shapes:
        shapes[shape.name].append(shape)
    files, seen = defaultdict(list), set()
    manual = {
        "Socket",
        "INVALID_SOCKET",
        "SOCKET_ERROR",
        "SOCKET_WOULDBLOCK",
        "SOCKET_WOULDBLOCK_CONNECT",
        "FD_BITS_ELEMENT_TYPE",
        "BITS_PER_FD_SET_MASK",
        "FD_ISSET",
    }
    for declaration in sorted(spec.declarations, key=declaration_group):
        code, name = declaration.code.rstrip(";"), declaration.name
        guard = condition(declaration.condition)
        if (guard, code) in seen:
            continue
        seen.add((guard, code))
        if name == "in_addr" and guard == "OS == .MACOS":
            continue  # shape supplemented from the Apple SDK netinet/in.h
        if "#char ," in code:
            continue  # incomplete character literal; FIONBIO has an authored wrapper
        procedure = re.match(r"^\w+\s*::\s*(?:inline\s+)?\((.*?)\)\s*(?:->|#|$)", code)
        if name in manual or (
            procedure
            and (":" in procedure[1] or not procedure[1])
            and "#foreign" not in code
            and "#elsewhere" not in code
        ):
            continue  # authored wrapper or accessor
        if re.search(r"::\s*(?:struct|union|enum(?:_flags)?)(?:\s|$)", code):
            candidates = [s for s in shapes[name] if condition(s.condition) == guard]
            if not candidates:
                candidates = [s for s in shapes[name] if not s.condition]
            if not candidates and len(shapes[name]) == 1:
                candidates = shapes[name]
            if not candidates:
                continue
            bodies = []
            for shape in candidates:
                body = shape.code
                if shape.member_list:
                    body = re.sub(
                        r"(\w+):\s*([^;{}]+?)\s+#overlay\s+(\w+);",
                        r"#overlay (\3) \1: \2;",
                        body,
                    )
                    body = re.sub(r"([^;{}\s])\s+}", r"\1; }", body)
                if body.startswith(name + " :: ") and "{" in body:
                    header = body[: body.index("{")]
                    if "(" not in header and not re.search(
                        r"#(?:align|no_padding)", header
                    ):
                        body = code + " " + body[body.index("{") :]
                bodies.append(
                    guarded(
                        body,
                        condition(shape.condition)
                        if condition(shape.condition) != guard
                        else "",
                    )
                )
            emitted = "\n".join(bodies)
        else:
            # Trailing declaration notes (`@FreesArgument`) follow the semicolon.
            signature, notes = split_notes(code)
            emitted = signature + ";" + notes
        target, residual = route(guard)
        files[target].append(guarded(emitted, residual))
    # Only the Windows names these declarations use are imported by name: a wildcard import would
    # let same-named types (notably the Windows GUI MSG versus the Socket flag enum) capture them.
    windows_spec = parse_spec(
        (ROOT / "docs/specs/stdlib/modules/windows.md").read_text()
    )
    external_names = {declaration.name for declaration in windows_spec.declarations}
    local_names = {declaration.name for declaration in spec.declarations}
    used_names = set(re.findall(r"\b[A-Za-z_]\w*\b", "\n".join(files["windows"])))
    dependencies = sorted((used_names & external_names) - local_names)
    generator = "tools/generators/generate_socket_abi.py"
    for target in OSES:
        header = f"// Native socket declarations for {target}, generated by {generator} from\n"
        header += "// docs/specs/stdlib/modules/socket.md. Edit the generator, not this file.\n"
        if target == "windows":
            header += '#scope_file\nWindows_Native :: #import "internal/bindings/windows-api";\n\n'
            header += "".join(
                f"{name} :: Windows_Native.{name};\n" for name in dependencies
            )
            header += f'ws2_32 :: #system_library "ws2_32"; {EXTERNAL}\n'
        else:
            header += '#scope_file\n#import "internal/bindings/posix-api";\n\n'
            header += (
                "// Unix select takes the native timeval through a private spelling.\n"
            )
            header += "TIMEVAL :: timeval;\n"
            header += f'libc :: #system_library "libc"; {EXTERNAL}\n'
        header += "#scope_export\n\n"
        path = ROOT / f"stdlib/internal/net/socket-abi-{target}.jai"
        body = "\n".join(files[target])
        if target == "linux":
            body = linux_word_sized(body)
        emit_generated(path, header + body, args.formatter, args.check)


if __name__ == "__main__":
    main()
