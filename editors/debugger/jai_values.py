"""Text for Jai values, shared by the LLDB and GDB visualizers (jai_lldb.py, jai_gdb.py).

Everything here works on raw memory through a `read(address, size) -> bytes` callable, so the
same rules give the same text in both debuggers. Values reached through an `Any` or a `Type` are
described by the program's own `Type_Info` records; the offsets below are their layout on a
64-bit target (stdlib/prelude/reflection.jai). `LAYOUTS` lists them by struct and member so a
debugger session can compare them with the debug information (`jai-check-layouts`).

See docs/targets/debugger-visualizers.md.
"""

import struct

POINTER_SIZE = 8

# Longest string shown in full; a longer one ends in `...`.
STRING_LIMIT = 1024
# Elements of an array, members of a table, and nesting shown in an inline summary.
INLINE_ELEMENTS = 16
INLINE_DEPTH = 4

# Type_Info_Tag (stdlib/prelude/reflection.jai).
INTEGER, FLOAT, BOOL, STRING, POINTER, PROCEDURE, VOID, STRUCT, ARRAY = range(9)
OVERLOAD_SET, ANY, ENUM, POLYMORPHIC_VARIABLE, TYPE, CODE = range(9, 15)
UNTYPED_LITERAL, UNTYPED_ENUM, VARIANT = 15, 16, 18

TAG_NAMES = {
    INTEGER: "INTEGER", FLOAT: "FLOAT", BOOL: "BOOL", STRING: "STRING", POINTER: "POINTER",
    PROCEDURE: "PROCEDURE", VOID: "VOID", STRUCT: "STRUCT", ARRAY: "ARRAY",
    OVERLOAD_SET: "OVERLOAD_SET", ANY: "ANY", ENUM: "ENUM",
    POLYMORPHIC_VARIABLE: "POLYMORPHIC_VARIABLE", TYPE: "TYPE", CODE: "CODE",
    UNTYPED_LITERAL: "UNTYPED_LITERAL", UNTYPED_ENUM: "UNTYPED_ENUM", VARIANT: "VARIANT",
}

# Byte offsets of the members the visualizers read.
LAYOUTS = {
    "Type_Info": {"type": 0, "runtime_size": 8},
    "Type_Info_Integer": {"signed": 16},
    "Type_Info_Pointer": {"pointer_to": 16},
    "Type_Info_Array": {"element_type": 16, "array_type": 24, "array_count": 32},
    "Type_Info_Procedure": {"argument_types": 16, "return_types": 32},
    "Type_Info_Enum": {"name": 16, "names": 40, "values": 56, "enum_type_flags": 72},
    "Type_Info_Struct": {"name": 16, "members": 64},
    "Type_Info_Struct_Member": {"name": 0, "type": 16, "offset_in_bytes": 24, "flags": 32},
    "Type_Info_Variant": {"name": 16, "variant_of": 32},
    "Any": {"type": 0, "value_pointer": 8},
    "string": {"count": 0, "data": 8},
}
STRUCT_MEMBER_SIZE = 64
ENUM_FLAGS = 0x1  # Enum_Type_Flags.FLAGS
MEMBER_CONSTANT = 0x1  # Type_Info_Struct_Member.Flags.CONSTANT
ARRAY_FIXED, ARRAY_VIEW, ARRAY_RESIZABLE = 0, 1, 2


class Memory:
    """Typed reads over a debugger's `read(address, size) -> bytes`."""

    def __init__(self, read):
        self.read = read

    def u(self, address, size):
        return int.from_bytes(self.read(address, size), "little", signed=False)

    def s(self, address, size):
        return int.from_bytes(self.read(address, size), "little", signed=True)

    def ptr(self, address):
        return self.u(address, POINTER_SIZE)

    def string(self, address):
        """The `string` stored at `address`, as (bytes shown, whether it was cut short)."""
        count = self.s(address, 8)
        data = self.ptr(address + 8)
        return self.text(data, count)

    def text(self, data, count):
        if count <= 0 or data == 0:
            return b"", False
        shown = min(count, STRING_LIMIT)
        return self.read(data, shown), shown < count

    def name(self, address):
        """A `string` member read as plain text (type and member names)."""
        raw, _ = self.string(address)
        return raw.decode("utf-8", "replace")


def quote(raw, cut=False):
    """`raw` bytes as a double-quoted literal with Jai escapes; `...` after it when cut short."""
    out = ['"']
    text = raw.decode("utf-8", "surrogateescape")
    escapes = {'"': '\\"', "\\": "\\\\", "\n": "\\n", "\r": "\\r", "\t": "\\t", "\0": "\\0"}
    for ch in text:
        code = ord(ch)
        if ch in escapes:
            out.append(escapes[ch])
        elif 0xDC80 <= code <= 0xDCFF:
            out.append("\\x%02x" % (code - 0xDC00))
        elif code < 0x20 or code == 0x7F:
            out.append("\\x%02x" % code)
        else:
            out.append(ch)
    out.append('"')
    if cut:
        out.append("...")
    return "".join(out)


def float_text(raw):
    """The shortest text that reads back as the same float32 or float64."""
    if len(raw) == 4:
        value = struct.unpack("<f", raw)[0]
        for digits in range(1, 10):
            text = "%.*g" % (digits, value)
            if struct.unpack("<f", struct.pack("<f", float(text)))[0] == value:
                break
    else:
        value = struct.unpack("<d", raw)[0]
        text = repr(value)
    if text in ("inf", "-inf", "nan"):
        return text
    if "e" not in text and "." not in text:
        text += ".0"
    return text


def enum_text(value, members, flags):
    """An enum value: its member's name, or for `enum_flags` the set bits as `A | B`.

    `members` is a list of (name, value) in declaration order. A value no member names is
    shown as a number; bits no flag names are shown in hex after the named ones.
    """
    for name, member in members:
        if member == value:
            return name
    if not flags:
        return str(value)
    if value == 0:
        return "0"
    parts = []
    covered = 0
    for name, member in members:
        if member != 0 and value & member == member and covered & member != member:
            parts.append(name)
            covered |= member
    rest = value & ~covered
    if rest:
        parts.append(hex(rest))
    return " | ".join(parts)


def tag(mem, info):
    return mem.u(info, 4)


def type_name(mem, info, depth=0):
    """The Jai name of the type `info` (a `*Type_Info`) describes, such as `[] string`."""
    if info == 0:
        return "null"
    if depth > INLINE_DEPTH * 2:
        return "..."
    kind = tag(mem, info)
    size = mem.s(info + 8, 8)
    if kind == INTEGER:
        return ("s" if mem.u(info + 16, 1) else "u") + str(size * 8)
    if kind == FLOAT:
        return "float%d" % (size * 8)
    simple = {BOOL: "bool", STRING: "string", VOID: "void", ANY: "Any", TYPE: "Type", CODE: "Code"}
    if kind in simple:
        return simple[kind]
    if kind == POINTER:
        return "*" + type_name(mem, mem.ptr(info + 16), depth + 1)
    if kind == ARRAY:
        elem = type_name(mem, mem.ptr(info + 16), depth + 1)
        array_type = mem.u(info + 24, 2)
        if array_type == ARRAY_FIXED:
            return "[%d] %s" % (mem.s(info + 32, 8), elem)
        return ("[] " if array_type == ARRAY_VIEW else "[..] ") + elem
    if kind in (STRUCT, ENUM, VARIANT):
        return mem.name(info + 16)
    if kind == PROCEDURE:
        args = ", ".join(type_name(mem, t, depth + 1) for t in pointers(mem, info + 16))
        rets = ", ".join(type_name(mem, t, depth + 1) for t in pointers(mem, info + 32))
        return "(%s)" % args + (" -> " + rets if rets else "")
    return TAG_NAMES.get(kind, "tag %d" % kind)


def pointers(mem, view):
    """The pointers in a `[] *Type_Info` stored at `view`."""
    count = min(mem.s(view, 8), 64)
    data = mem.ptr(view + 8)
    return [mem.ptr(data + i * POINTER_SIZE) for i in range(max(count, 0))]


def enum_members(mem, info):
    """(name, value) pairs of the enum `info` describes, and whether it is `enum_flags`."""
    names_count = mem.s(info + 40, 8)
    names = mem.ptr(info + 48)
    values = mem.ptr(info + 64)
    count = min(names_count, mem.s(info + 56, 8), 4096)
    members = [(mem.name(names + i * 16), mem.s(values + i * 8, 8)) for i in range(max(count, 0))]
    return members, bool(mem.u(info + 72, 2) & ENUM_FLAGS)


def value_text(mem, info, address, depth=0):
    """The value of type `info` stored at `address`, as the visualizers show it."""
    if info == 0:
        return "null"
    if address == 0:
        return "<no value>"
    kind = tag(mem, info)
    size = mem.s(info + 8, 8)
    if depth > INLINE_DEPTH:
        return "{...}"
    if kind == INTEGER:
        signed = mem.u(info + 16, 1)
        return str(mem.s(address, size) if signed else mem.u(address, size))
    if kind == FLOAT:
        return float_text(mem.read(address, size))
    if kind == BOOL:
        return "true" if mem.u(address, 1) else "false"
    if kind == STRING:
        return quote(*mem.string(address))
    if kind in (POINTER, PROCEDURE):
        target = mem.ptr(address)
        return "null" if target == 0 else "0x%x" % target
    if kind == TYPE:
        return type_name(mem, mem.ptr(address))
    if kind == ENUM:
        members, flags = enum_members(mem, info)
        value = mem.s(address, size) if size else 0
        if flags and value < 0:
            value &= (1 << (size * 8)) - 1
        return enum_text(value, members, flags)
    if kind == ANY:
        return any_text(mem, address, depth + 1)
    if kind == ARRAY:
        return array_text(mem, info, address, depth)
    if kind == STRUCT:
        return struct_text(mem, info, address, depth)
    if kind == VARIANT:
        return value_text(mem, mem.ptr(info + 32), address, depth)
    return "<%s>" % TAG_NAMES.get(kind, "tag %d" % kind)


def any_text(mem, address, depth=0):
    """An `Any` stored at `address`: `(type) value`."""
    return any_parts_text(mem, mem.ptr(address), mem.ptr(address + 8), depth)


def any_parts_text(mem, info, value, depth=0):
    """An `Any` from its two members: `(type) value`, or `(null)` with no type."""
    if info == 0:
        return "(null)"
    return "(%s) %s" % (type_name(mem, info), value_text(mem, info, value, depth))


def elements_text(mem, elem, data, count, depth):
    size = mem.s(elem + 8, 8)
    shown = [value_text(mem, elem, data + i * size, depth + 1) for i in range(min(count, INLINE_ELEMENTS))]
    if count > INLINE_ELEMENTS:
        shown.append("...")
    return "[" + ", ".join(shown) + "]"


def array_text(mem, info, address, depth):
    elem = mem.ptr(info + 16)
    array_type = mem.u(info + 24, 2)
    if array_type == ARRAY_FIXED:
        count, data = mem.s(info + 32, 8), address
    else:
        count, data = mem.s(address, 8), mem.ptr(address + 8)
    return elements_text(mem, elem, data, max(count, 0), depth)


def struct_text(mem, info, address, depth):
    members = mem.s(info + 64, 8)
    data = mem.ptr(info + 72)
    parts = []
    for i in range(min(max(members, 0), 256)):
        m = data + i * STRUCT_MEMBER_SIZE
        offset = mem.s(m + 24, 8)
        if mem.u(m + 32, 4) & MEMBER_CONSTANT or offset < 0:
            continue
        name = mem.name(m)
        parts.append("%s = %s" % (name, value_text(mem, mem.ptr(m + 16), address + offset, depth + 1)))
    return "{" + ", ".join(parts) + "}"


def jai_integer_types():
    """The typedef names the compiler gives integer types; an enum based on one is a Jai enum."""
    return {p + str(bits) for p in "su" for bits in (8, 16, 32, 64)}


def is_jai_enum_base(name):
    """Whether an enum whose integer type is named `name` was declared in Jai, and is `enum_flags`.

    Returns None for an enum from another language.
    """
    if name.startswith("enum_flags "):
        return True
    if name in jai_integer_types():
        return False
    return None
