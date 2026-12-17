"""GDB pretty-printers for programs built by jaic.

Load with `source /path/to/jai_gdb.py` (in ~/.gdbinit to load it every time). `jacket debugger`
prints the line for this installation. `disable pretty-printer global jai` shows the raw layouts
again; `info pretty-printer` lists the printers.

Shown: `string` as text, `[] T` and `[..] T` as their elements, `Any` as `(type) value`,
`Type` and `*Type_Info` as the type they describe, Jai enums by member name (`A | B` for
`enum_flags`), `Table` as its entries and `String_Builder` as its text.
`jai-check-layouts` compares the Type_Info offsets these use with the debug information.
See docs/targets/debugger-visualizers.md.
"""

import os
import re
import sys

import gdb
import gdb.printing

sys.path.insert(0, os.path.dirname(os.path.abspath(os.path.expanduser(__file__))))
import jai_values as jv  # noqa: E402

TYPE_INFO = re.compile(r"^Type_Info(_(Integer|Float|String|Pointer|Procedure|Struct|Array|Enum|Variant))?$")
ARRAY = re.compile(r"^\[(\.\.)?\] ")
TABLE = re.compile(r"^Table\(.*\)$")  # not a nested `Table(...)::Entry`
FIRST_VALID_HASH = 2  # Table entries with a smaller hash are empty or removed.


def read(address, size):
    if size <= 0:
        return b""
    try:
        return bytes(gdb.selected_inferior().read_memory(address, size))
    except gdb.MemoryError as error:
        raise MemoryError(str(error))


MEMORY = jv.Memory(read)


def guarded(text):
    try:
        return text()
    except MemoryError:
        return "<unreadable>"


def address(pointer):
    return int(pointer)


class StringPrinter:
    """`string`: the text between quotes, `...` after it when longer than STRING_LIMIT."""

    def __init__(self, value):
        self.value = value

    def to_string(self):
        count = int(self.value["count"])
        data = address(self.value["data"])
        return guarded(lambda: jv.quote(*MEMORY.text(data, count)))


class ArrayPrinter:
    """`[] T` and `[..] T`: the count (and allocated room) and the elements."""

    def __init__(self, value):
        self.value = value
        self.resizable = any(f.name == "allocated" for f in value.type.strip_typedefs().fields())

    def to_string(self):
        text = "count %d" % int(self.value["count"])
        if self.resizable:
            text += ", allocated %d" % int(self.value["allocated"])
        return text

    def children(self):
        data = self.value["data"]
        if address(data) == 0:
            return
        for i in range(max(int(self.value["count"]), 0)):
            yield "[%d]" % i, (data + i).dereference()

    def display_hint(self):
        return "array"


class AnyPrinter:
    """`Any`: `(type) value`, read through the value's `Type_Info`."""

    def __init__(self, value):
        self.value = value

    def to_string(self):
        info = address(self.value["type"])
        data = address(self.value["value_pointer"])
        return guarded(lambda: jv.any_parts_text(MEMORY, info, data))


class TypePrinter:
    """`Type` and `*Type_Info`: the address and the name of the type described."""

    def __init__(self, value):
        self.value = value

    def to_string(self):
        where = address(self.value)
        if where == 0:
            return "null"
        return guarded(lambda: "0x%x %s" % (where, jv.type_name(MEMORY, where)))


class TypeInfoPrinter:
    """A `Type_Info` itself: the name of the type described, then its members."""

    def __init__(self, value):
        self.value = value

    def to_string(self):
        return guarded(lambda: jv.type_name(MEMORY, address(self.value.address)))

    def children(self):
        for field in self.value.type.strip_typedefs().fields():
            yield field.name, self.value[field]


class EnumPrinter:
    """A Jai enum: its member's name, `A | B` for set flags, a number for unnamed values."""

    def __init__(self, value, flags):
        self.value = value
        self.flags = flags

    def to_string(self):
        enum = self.value.type.strip_typedefs()
        bits = enum.sizeof * 8
        value = int(self.value)
        members = [(f.name, int(f.enumval)) for f in enum.fields()]
        if self.flags:
            value &= (1 << bits) - 1
            members = [(name, v & ((1 << bits) - 1)) for name, v in members]
        return jv.enum_text(value, members, self.flags)


class TablePrinter:
    """`Table`: its count and entries, as `["one"] = 1`."""

    def __init__(self, value):
        self.value = value

    def to_string(self):
        return "count %d" % int(self.value["count"])

    def children(self):
        entries = self.value["entries"]
        data = entries["data"]
        if address(data) == 0:
            return
        for i in range(max(int(entries["count"]), 0)):
            entry = (data + i).dereference()
            if int(entry["hash"]) >= FIRST_VALID_HASH:
                yield "key", entry["key"]
                yield "value", entry["value"]

    def display_hint(self):
        return "map"


class BuilderPrinter:
    """`String_Builder`: the length of the text so far and the text, across all its buffers."""

    def __init__(self, value):
        self.value = value

    def to_string(self):
        return guarded(self.text)

    def text(self):
        if not int(self.value["initialized"]):
            return 'count 0, ""'
        buffer = self.value["current_buffer"].type.strip_typedefs().target().strip_typedefs()
        offsets = {f.name: f.bitpos // 8 for f in buffer.fields()}
        where = address(self.value["initial_bytes"].address)
        total = 0
        text = b""
        seen = 0
        while where and seen < 1 << 16:
            count = MEMORY.s(where + offsets["count"], 8)
            if count > 0:
                total += count
                room = jv.STRING_LIMIT - len(text)
                if room > 0:
                    text += MEMORY.read(where + buffer.sizeof, min(count, room))
            where = MEMORY.ptr(where + offsets["next"])
            seen += 1
        return "count %d, %s" % (total, jv.quote(text, total > len(text)))


def enum_flags(enum):
    """True for an `enum_flags`, False for another Jai enum, None for a non-Jai enum."""
    try:
        base = enum.target()
    except RuntimeError:
        return None
    return jv.is_jai_enum_base(base.name or "")


class JaiPrinter(gdb.printing.PrettyPrinter):
    """Chooses a printer by the name the debug information gives the value's type."""

    def __init__(self):
        names = ["string", "array", "Any", "Type", "Type_Info", "enum", "Table", "String_Builder"]
        super().__init__("jai", [gdb.printing.SubPrettyPrinter(n) for n in names])

    def enabled_printer(self, name):
        return any(s.name == name and s.enabled for s in self.subprinters)

    def __call__(self, value):
        if not self.enabled:
            return None
        written = value.type
        name = written.name or ""
        if name == "Type" and self.enabled_printer("Type"):
            return TypePrinter(value)
        basic = written.strip_typedefs()
        if basic.code == gdb.TYPE_CODE_PTR:
            target = basic.target().strip_typedefs().name or ""
            if TYPE_INFO.match(target) and self.enabled_printer("Type_Info"):
                return TypePrinter(value)
            return None
        if basic.code == gdb.TYPE_CODE_ENUM:
            flags = enum_flags(basic)
            if flags is not None and self.enabled_printer("enum"):
                return EnumPrinter(value, flags)
            return None
        tag = basic.tag or basic.name or ""
        if tag == "string" and self.enabled_printer("string"):
            return StringPrinter(value)
        if ARRAY.match(tag) and self.enabled_printer("array"):
            return ArrayPrinter(value)
        if tag == "Any" and self.enabled_printer("Any"):
            return AnyPrinter(value)
        if TYPE_INFO.match(tag) and self.enabled_printer("Type_Info"):
            return TypeInfoPrinter(value)
        if TABLE.match(tag) and self.enabled_printer("Table"):
            return TablePrinter(value)
        if tag == "String_Builder" and self.enabled_printer("String_Builder"):
            return BuilderPrinter(value)
        return None


class CheckLayouts(gdb.Command):
    """jai-check-layouts: compare the Type_Info offsets the printers use with the debug info."""

    def __init__(self):
        super().__init__("jai-check-layouts", gdb.COMMAND_DATA)

    def invoke(self, argument, from_tty):
        problems = []
        for name, members in sorted(jv.LAYOUTS.items()):
            try:
                found = gdb.lookup_type("struct " + name)
            except gdb.error:
                problems.append("%s: not in the debug information" % name)
                continue
            fields = {f.name: f.bitpos // 8 for f in found.fields()}
            for member, offset in sorted(members.items()):
                actual = fields.get(member)
                if actual != offset:
                    problems.append("%s.%s: printers use %d, debug information says %s"
                                    % (name, member, offset, actual))
        if problems:
            raise gdb.GdbError("\n".join(problems))
        print("jai layouts: ok (%d structs)" % len(jv.LAYOUTS))


gdb.printing.register_pretty_printer(None, JaiPrinter(), replace=True)
CheckLayouts()
