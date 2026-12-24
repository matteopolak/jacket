"""LLDB data formatters for programs built by jaic.

Load with `command script import /path/to/jai_lldb.py` (in ~/.lldbinit to load it every time).
`jacket debugger` prints the line for this installation. The formatters live in the `jai`
category; `type category disable jai` shows the raw layouts again.

Shown: `string` as text, `[] T` and `[..] T` as their elements, `Any` as `(type) value`,
`Type` and `*Type_Info` as the type they describe, Jai enums by member name (`A | B` for
`enum_flags`), `Table` as its entries and `String_Builder` as its text.
`jai-check-layouts` compares the Type_Info offsets these use with the debug information.
See docs/targets/debugger-visualizers.md.
"""

import os
import sys

import lldb

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import jai_values as jv  # noqa: E402

TYPE_INFO_STRUCTS = "Integer|Float|String|Pointer|Procedure|Struct|Array|Enum|Variant"
FIRST_VALID_HASH = 2  # Table entries with a smaller hash are empty or removed.


def memory(valobj):
    process = valobj.GetProcess()

    def read(address, size):
        if size <= 0:
            return b""
        error = lldb.SBError()
        data = process.ReadMemory(address, size, error)
        if not error.Success() or data is None:
            raise MemoryError("cannot read %d bytes at 0x%x" % (size, address))
        return bytes(data)

    return jv.Memory(read)


def raw(valobj):
    return valobj.GetNonSyntheticValue()


def unsigned(valobj, name):
    return raw(valobj).GetChildMemberWithName(name).GetValueAsUnsigned()


def signed(valobj, name):
    return raw(valobj).GetChildMemberWithName(name).GetValueAsSigned()


def guarded(summary):
    """A summary that shows `<unreadable>` instead of failing on memory it cannot read."""

    def run(valobj, internal_dict):
        try:
            return summary(valobj)
        except MemoryError:
            return "<unreadable>"

    run.__name__ = summary.__name__
    run.__doc__ = summary.__doc__
    return run


@guarded
def string_summary(valobj):
    """`string`: the text between quotes, `...` after it when longer than STRING_LIMIT."""
    count = signed(valobj, "count")
    data = unsigned(valobj, "data")
    return jv.quote(*memory(valobj).text(data, count))


@guarded
def array_summary(valobj):
    """`[] T`: its count; `[..] T`: its count and allocated room."""
    text = "count %d" % signed(valobj, "count")
    if raw(valobj).GetChildMemberWithName("allocated").IsValid():
        text += ", allocated %d" % signed(valobj, "allocated")
    return text


class ArrayProvider:
    """The elements of a `[] T` or `[..] T` as its children."""

    def __init__(self, valobj, internal_dict):
        self.valobj = valobj
        self.update()

    def update(self):
        value = raw(self.valobj)
        data = value.GetChildMemberWithName("data")
        self.count = max(value.GetChildMemberWithName("count").GetValueAsSigned(), 0)
        self.data = data.GetValueAsUnsigned()
        self.elem = data.GetType().GetPointeeType()
        self.size = self.elem.GetByteSize()
        return False

    def num_children(self):
        return self.count if self.data else 0

    def get_child_index(self, name):
        try:
            return int(name.strip("[]"))
        except ValueError:
            return -1

    def get_child_at_index(self, index):
        if index < 0 or index >= self.num_children():
            return None
        address = self.data + index * self.size
        return self.valobj.CreateValueFromAddress("[%d]" % index, address, self.elem)

    def has_children(self):
        return True


@guarded
def any_summary(valobj):
    """`Any`: `(type) value`, read through the value's `Type_Info`."""
    return jv.any_parts_text(memory(valobj), unsigned(valobj, "type"), unsigned(valobj, "value_pointer"))


def address_of(valobj):
    """The address a `*Type_Info` or `Type` holds, or where a `Type_Info` itself is."""
    if valobj.GetType().GetCanonicalType().IsPointerType():
        return valobj.GetValueAsUnsigned()
    return valobj.GetLoadAddress()


@guarded
def type_info_summary(valobj):
    """`Type`, `Type_Info` and `*Type_Info`: the name of the type described, `null` for none."""
    return jv.type_name(memory(valobj), address_of(valobj))


def enum_kind(sbtype):
    """True for an `enum_flags`, False for another Jai enum, None for a non-Jai type."""
    if sbtype.GetTypeClass() != lldb.eTypeClassEnumeration:
        return None
    return jv.is_jai_enum_base(sbtype.GetEnumerationIntegerType().GetName())


def is_jai_enum(sbtype, internal_dict):
    return enum_kind(sbtype.GetCanonicalType()) is not None


def enum_summary(valobj, internal_dict):
    """A Jai enum: its member's name, `A | B` for set flags, a number for unnamed values."""
    sbtype = valobj.GetType().GetCanonicalType()
    flags = enum_kind(sbtype)
    members = sbtype.GetEnumMembers()
    if flags:
        value = valobj.GetValueAsUnsigned()
        pairs = [(m.GetName(), m.GetValueAsUnsigned()) for m in members]
    else:
        value = valobj.GetValueAsSigned()
        pairs = [(m.GetName(), m.GetValueAsSigned()) for m in members]
    return jv.enum_text(value, pairs, bool(flags))


def table_entries(valobj):
    """The occupied entries of a `Table`, as SBValues of its `Entry` struct."""
    entries = raw(valobj).GetChildMemberWithName("entries")
    count = max(entries.GetChildMemberWithName("count").GetValueAsSigned(), 0)
    data = entries.GetChildMemberWithName("data")
    base = data.GetValueAsUnsigned()
    entry = data.GetType().GetPointeeType()
    size = entry.GetByteSize()
    found = []
    if base == 0:
        return found
    for i in range(count):
        item = valobj.CreateValueFromAddress("entry", base + i * size, entry)
        if item.GetChildMemberWithName("hash").GetValueAsUnsigned() >= FIRST_VALID_HASH:
            found.append(item)
    return found


@guarded
def table_summary(valobj):
    """`Table`: how many entries it holds."""
    return "count %d" % signed(valobj, "count")


def shown(value):
    """How LLDB shows `value` on one line: its summary, else its value."""
    return value.GetSummary() or value.GetValue() or ""


class TableProvider:
    """The entries of a `Table` as children named by their keys: `["one"] = 1`."""

    def __init__(self, valobj, internal_dict):
        self.valobj = valobj
        self.update()

    def update(self):
        try:
            self.entries = table_entries(self.valobj)
        except MemoryError:
            self.entries = []
        return False

    def num_children(self):
        return len(self.entries)

    def get_child_index(self, name):
        for i, entry in enumerate(self.entries):
            if "[%s]" % shown(entry.GetChildMemberWithName("key")) == name:
                return i
        return -1

    def get_child_at_index(self, index):
        if index < 0 or index >= len(self.entries):
            return None
        entry = self.entries[index]
        key = shown(entry.GetChildMemberWithName("key"))
        value = entry.GetChildMemberWithName("value")
        return value.CreateValueFromAddress("[%s]" % key, value.GetLoadAddress(), value.GetType())

    def has_children(self):
        return True


@guarded
def builder_summary(valobj):
    """`String_Builder`: the length of the text so far and the text, across all its buffers."""
    value = raw(valobj)
    mem = memory(valobj)
    if not value.GetChildMemberWithName("initialized").GetValueAsUnsigned():
        return 'count 0, ""'
    buffer = value.GetChildMemberWithName("current_buffer").GetType().GetPointeeType()
    header = buffer.GetByteSize()
    offsets = {buffer.GetFieldAtIndex(i).GetName(): buffer.GetFieldAtIndex(i).GetOffsetInBytes()
               for i in range(buffer.GetNumberOfFields())}
    address = value.GetChildMemberWithName("initial_bytes").GetLoadAddress()
    total = 0
    text = b""
    seen = 0
    while address and seen < 1 << 16:
        count = mem.s(address + offsets["count"], 8)
        if count > 0:
            total += count
            room = jv.STRING_LIMIT - len(text)
            if room > 0:
                text += mem.read(address + header, min(count, room))
        address = mem.ptr(address + offsets["next"])
        seen += 1
    return "count %d, %s" % (total, jv.quote(text, total > len(text)))


def check_layouts(debugger, command, result, internal_dict):
    """jai-check-layouts: compare the Type_Info offsets the formatters use with the debug info."""
    target = debugger.GetSelectedTarget()
    problems = []
    for name, members in sorted(jv.LAYOUTS.items()):
        sbtype = target.FindFirstType(name)
        if not sbtype.IsValid():
            problems.append("%s: not in the debug information" % name)
            continue
        fields = {sbtype.GetFieldAtIndex(i).GetName(): sbtype.GetFieldAtIndex(i).GetOffsetInBytes()
                  for i in range(sbtype.GetNumberOfFields())}
        for member, offset in sorted(members.items()):
            actual = fields.get(member)
            if actual != offset:
                problems.append("%s.%s: formatters use %d, debug information says %s"
                                % (name, member, offset, actual))
    if problems:
        result.SetError("\n".join(problems))
    else:
        result.AppendMessage("jai layouts: ok (%d structs)" % len(jv.LAYOUTS))


def __lldb_init_module(debugger, internal_dict):
    module = __name__
    arrays = r"^\[(\.\.)?\] "
    type_info = r"^Type_Info(_(%s))?$" % TYPE_INFO_STRUCTS
    commands = [
        # lldb shows a one-byte integer as a character.
        "type format add -w jai -f unsigned u8",
        "type format add -w jai -f decimal s8",
        "type summary add -w jai -F %s.string_summary string" % module,
        "type summary add -w jai -e -x -F %s.array_summary '%s'" % (module, arrays),
        "type synthetic add -w jai -x -l %s.ArrayProvider '%s'" % (module, arrays),
        "type summary add -w jai -F %s.any_summary Any" % module,
        "type summary add -w jai -e -x -F %s.type_info_summary '%s'" % (module, type_info),
        "type summary add -w jai -F %s.type_info_summary Type" % module,
        "type summary add -w jai -v -F %s.enum_summary --recognizer-function %s.is_jai_enum"
        % (module, module),
        r"type summary add -w jai -e -x -F %s.table_summary '^Table\(.*\)$'" % module,
        r"type synthetic add -w jai -x -l %s.TableProvider '^Table\(.*\)$'" % module,
        "type summary add -w jai -F %s.builder_summary String_Builder" % module,
        "command script add -o -f %s.check_layouts jai-check-layouts" % module,
        "type category enable jai",
    ]
    for command in commands:
        result = lldb.SBCommandReturnObject()
        debugger.GetCommandInterpreter().HandleCommand(command, result)
        if not result.Succeeded():
            raise RuntimeError("jai_lldb: `%s` failed: %s" % (command, result.GetError()))
