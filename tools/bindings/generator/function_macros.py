"""Declarations for the C macros that Bindings_Generator does not bind, written from the header's own text.

Bindings_Generator binds function-like macros itself (`function_macros` in `generate.jai`). This file writes the
object-like macros that are another name for a C type:

    declarations('X11', read_header)   # the text to append to the module's generated declarations

Docs: docs/maintainers/tools/native-bindings.md.
"""

import re

# Object-like macros that are another name for a C type, as {module: (pin, [(name, header)])}: written
# `name :: <that type>;`.
TYPE_ALIASES = {
    'X11': ('x11', [('Bool', 'include/X11/Xlib.h'), ('Status', 'include/X11/Xlib.h')]),
}

C_TYPES = {'int': 's32', 'unsigned': 'u32', 'long': 's64', 'char': 'u8', 'short': 's16', 'void': 'void'}


def jai_type(c_type):
    """A C type a macro names, as the Jai type: the C names of the fundamental types, any other as it is."""
    names = c_type.split()
    if names and names[0] == 'unsigned' and len(names) > 1:
        return {'long': 'u64', 'int': 'u32', 'short': 'u16', 'char': 'u8'}.get(names[-1], 'u32')
    return C_TYPES.get(c_type, c_type)


def alias(header, name):
    """`name :: <type>;` for `#define name <C type>`."""
    found = re.search(r'^[ \t]*#[ \t]*define[ \t]+' + re.escape(name) + r'[ \t]+([A-Za-z_][\w ]*?)[ \t]*$', header, re.M)
    if not found:
        raise ValueError(f'no `#define {name} <type>` in the header')
    return f'// The C macro `{name}`, another name for `{found.group(1)}`.\n{name} :: {jai_type(found.group(1))};\n'


def declarations(module, read):
    """The text to append to the module's declarations: `read(pin, header)` is the text of a header of a pin."""
    pin, aliases = TYPE_ALIASES[module]
    return '\n'.join(alias(read(pin, header), name) for name, header in aliases)
