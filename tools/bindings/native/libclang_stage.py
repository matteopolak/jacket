"""Which LLVM install a staged libclang comes from.

A package manager reaches the library through a chain of links: apt's `/usr/lib/llvm-23/lib/libclang.so` leads to
`libclang-23.so.1` and on to `/usr/lib/x86_64-linux-gnu/libclang-23.so.23`, a folder shared by every LLVM version.
So the install is the first file along the chain that sits beside a `clang/<major>` resource folder, not the last one.

    from_llvm(staged_libclang, '23')   # Path('/usr/lib/llvm-23/lib/libclang.so') on apt's layout
"""

import os


def chain(path):
    """`path` and every file its links lead to, in order; a loop ends the chain."""
    seen = []
    while path not in seen:
        seen.append(path)
        if not path.is_symlink():
            break
        path = path.parent / os.readlink(path)
    return seen


def from_llvm(path, major):
    """The first file along `path`'s links that lies in LLVM `major`'s library folder, or None."""
    return next((p for p in chain(path) if (p.parent / 'clang' / major).is_dir()), None)
