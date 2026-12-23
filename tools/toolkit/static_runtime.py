"""The linker arguments that put Microsoft's C runtime inside a program `jaic` builds, as the Rust tools of a
release have it: such a program starts on a machine without the Visual C++ redistributable.

    jaic main.jai $(python3 tools/toolkit/static_runtime.py) -exe main    # Windows; prints nothing elsewhere

`jaic` links the DLL runtime (`msvcrt`, which brings `vcruntime` and `ucrt`); the arguments take those out and
name the static ones.
"""

import platform

DYNAMIC = ("msvcrt", "vcruntime", "ucrt")
STATIC = ("libcmt", "libvcruntime", "libucrt")


def arguments(system: str | None = None) -> list[str]:
    """>>> arguments("Windows")[:4]
    ['-link_arg', '/NODEFAULTLIB:msvcrt.lib', '-link_arg', '/NODEFAULTLIB:vcruntime.lib']
    >>> arguments("Windows")[-2:]
    ['-link_arg', 'libucrt.lib']
    >>> arguments("Linux")
    []
    """
    if (system or platform.system()) != "Windows":
        return []
    linker = [f"/NODEFAULTLIB:{name}.lib" for name in DYNAMIC] + [f"{name}.lib" for name in STATIC]
    return [part for argument in linker for part in ("-link_arg", argument)]


if __name__ == "__main__":
    print(" ".join(arguments()))
