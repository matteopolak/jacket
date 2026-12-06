"""Reads what the Bindings need from a Windows metadata file (`Windows.Win32.winmd`): which parameters of a function
are optional, and which parameters take one of the metadata's enums or its `BOOL`.

A winmd file is an ECMA-335 assembly. Only the tables up to `CustomAttribute` are read: `TypeDef` names a type, the
range of `Field` rows that are its members and its base type; `MethodDef` names a function, its signature and the
range of `Param` rows that are its parameters; `Constant` gives a field its value and `CustomAttribute` marks an enum
`[Flags]`. A parameter whose `Flags` carry `Optional` (0x0010) may be left out by the caller.
"""

import struct

OPTIONAL = 0x0010

MODULE, TYPE_REF, TYPE_DEF, FIELD_PTR, FIELD, METHOD_PTR, METHOD_DEF, PARAM_PTR, PARAM = range(9)
INTERFACE_IMPL, MEMBER_REF, CONSTANT, CUSTOM_ATTRIBUTE = range(9, 13)
TYPE_SPEC, MODULE_REF = 0x1B, 0x1A

# The tables that a coded index selects with its tag, in tag order.
RESOLUTION_SCOPE = (MODULE, MODULE_REF, 0x23, TYPE_REF)
TYPE_DEF_OR_REF = (TYPE_DEF, TYPE_REF, TYPE_SPEC)
HAS_CONSTANT = (FIELD, PARAM, 0x17)
HAS_CUSTOM_ATTRIBUTE = (METHOD_DEF, FIELD, TYPE_REF, TYPE_DEF, PARAM, INTERFACE_IMPL, MEMBER_REF, MODULE, 0x0E, 0x17,
                        0x14, 0x11, MODULE_REF, TYPE_SPEC, 0x20, 0x23, 0x26, 0x27, 0x28, 0x2A, 0x2C, 0x2B)
MEMBER_REF_PARENT = (TYPE_DEF, TYPE_REF, MODULE_REF, METHOD_DEF, TYPE_SPEC)
CUSTOM_ATTRIBUTE_TYPE = (None, None, METHOD_DEF, MEMBER_REF, None)

# Signature element types (ECMA-335 II.23.1.16): the integers an enum can be made of, by width and signedness.
INTEGERS = {0x02: 's8', 0x04: 's8', 0x05: 'u8', 0x06: 's16', 0x07: 'u16', 0x08: 's32', 0x09: 'u32', 0x0A: 's64',
            0x0B: 'u64', 0x18: 's64', 0x19: 'u64', 0x03: 'u16'}
VALUE_TYPE, CLASS, POINTER, REQUIRED, OPTIONAL_MODIFIER = 0x11, 0x12, 0x0F, 0x1F, 0x20


def _metadata_root(data):
    """The `(offset, size)` of each stream of the metadata, by name."""
    pe = struct.unpack_from('<I', data, 0x3C)[0]
    sections = struct.unpack_from('<H', data, pe + 6)[0]
    optional_size = struct.unpack_from('<H', data, pe + 20)[0]
    optional = pe + 24
    magic = struct.unpack_from('<H', data, optional)[0]
    directories = optional + (112 if magic == 0x20B else 96)
    clr_rva = struct.unpack_from('<I', data, directories + 14 * 8)[0]
    table = optional + optional_size

    def file_offset(rva):
        for number in range(sections):
            virtual_size, virtual, raw_size, raw = struct.unpack_from('<IIII', data, table + number * 40 + 8)
            if virtual <= rva < virtual + max(virtual_size, raw_size):
                return rva - virtual + raw
        raise ValueError('winmd: a relative address is in no section')

    clr = file_offset(clr_rva)
    root = file_offset(struct.unpack_from('<I', data, clr + 8)[0])
    if data[root:root + 4] != b'BSJB':
        raise ValueError('winmd: the metadata root is missing')
    version = struct.unpack_from('<I', data, root + 12)[0]
    cursor = root + 16 + version
    count = struct.unpack_from('<H', data, cursor + 2)[0]
    cursor += 4
    streams = {}
    for _ in range(count):
        offset, size = struct.unpack_from('<II', data, cursor)
        end = data.index(b'\0', cursor + 8)
        streams[data[cursor + 8:end].decode()] = (root + offset, size)
        cursor = (end + 4) & ~3
    return streams


class Tables:
    """The rows of the metadata tables up to `CustomAttribute`, read on demand: `read(table, row, column)`."""

    def __init__(self, data):
        self.data = data
        streams = _metadata_root(data)
        self.strings, _ = streams['#Strings']
        self.blobs, _ = streams['#Blob']
        tables_start, _ = streams['#~']
        heap_sizes = data[tables_start + 6]
        valid = struct.unpack_from('<Q', data, tables_start + 8)[0]
        cursor = tables_start + 24
        self.rows = {}
        for number in range(64):
            if valid >> number & 1:
                self.rows[number] = struct.unpack_from('<I', data, cursor)[0]
                cursor += 4

        def index(table):
            return 4 if self.rows.get(table, 0) >= 1 << 16 else 2

        def coded(tables):
            bits = (len(tables) - 1).bit_length()
            return 4 if max(self.rows.get(table, 0) for table in tables if table is not None) >= 1 << (16 - bits) else 2

        string = 4 if heap_sizes & 1 else 2
        guid = 4 if heap_sizes & 2 else 2
        blob = 4 if heap_sizes & 4 else 2
        self.layout = {
            MODULE: [2, string, guid, guid, guid],
            TYPE_REF: [coded(RESOLUTION_SCOPE), string, string],
            TYPE_DEF: [4, string, string, coded(TYPE_DEF_OR_REF), index(FIELD), index(METHOD_DEF)],
            FIELD_PTR: [index(FIELD)],
            FIELD: [2, string, blob],
            METHOD_PTR: [index(METHOD_DEF)],
            METHOD_DEF: [4, 2, 2, string, blob, index(PARAM)],
            PARAM_PTR: [index(PARAM)],
            PARAM: [2, 2, string],
            INTERFACE_IMPL: [index(TYPE_DEF), coded(TYPE_DEF_OR_REF)],
            MEMBER_REF: [coded(MEMBER_REF_PARENT), string, blob],
            CONSTANT: [2, coded(HAS_CONSTANT), blob],
            CUSTOM_ATTRIBUTE: [coded(HAS_CUSTOM_ATTRIBUTE), coded(CUSTOM_ATTRIBUTE_TYPE), blob],
        }
        self.starts = {}
        for number in range(CUSTOM_ATTRIBUTE + 1):
            self.starts[number] = cursor
            cursor += self.rows.get(number, 0) * sum(self.layout[number])

    def count(self, table):
        return self.rows.get(table, 0)

    def read(self, table, row, column):
        widths = self.layout[table]
        offset = self.starts[table] + row * sum(widths) + sum(widths[:column])
        return int.from_bytes(self.data[offset:offset + widths[column]], 'little')

    def string(self, offset):
        start = self.strings + offset
        return self.data[start:self.data.index(b'\0', start)].decode()

    def blob(self, offset):
        start = self.blobs + offset
        size, start = _compressed(self.data, start)
        return self.data[start:start + size]

    def span(self, table, row, column, member_table):
        """The rows of `member_table` that row `row` of `table` owns: from its own index to the next row's."""
        first = self.read(table, row, column) - 1
        last = self.read(table, row + 1, column) - 1 if row + 1 < self.count(table) else self.count(member_table)
        return range(first, last)


def _compressed(data, at):
    """An unsigned integer in the compressed form of ECMA-335 II.23.2, and the offset after it."""
    first = data[at]
    if first & 0x80 == 0:
        return first, at + 1
    if first & 0xC0 == 0x80:
        return (first & 0x3F) << 8 | data[at + 1], at + 2
    return (first & 0x1F) << 24 | data[at + 1] << 16 | data[at + 2] << 8 | data[at + 3], at + 4


def _decode(coded, tables):
    bits = (len(tables) - 1).bit_length()
    return tables[coded & ((1 << bits) - 1)], (coded >> bits) - 1


def _each_function(tables):
    """Each function of the metadata, as `(name, signature, parameter rows)`."""
    for method in range(tables.count(METHOD_DEF)):
        yield (tables.string(tables.read(METHOD_DEF, method, 3)), tables.blob(tables.read(METHOD_DEF, method, 4)),
               tables.span(METHOD_DEF, method, 5, PARAM))


def optional_parameters(data):
    """The optional parameters of each function in the winmd file `data`, as `{function: [parameter, ...]}`.

    A name that more than one type declares keeps only the parameters optional in all of them.

    >>> optional_parameters(open('Windows.Win32.winmd', 'rb').read())['ReadFile']  # doctest: +SKIP
    ['lpBuffer', 'lpNumberOfBytesRead', 'lpOverlapped']
    """
    tables = Tables(data)
    result = {}
    for function, _, params in _each_function(tables):
        optional = []
        for param in params:
            if tables.read(PARAM, param, 1) and tables.read(PARAM, param, 0) & OPTIONAL:
                optional.append(tables.string(tables.read(PARAM, param, 2)))
        known = result.get(function)
        result[function] = optional if known is None else [p for p in known if p in optional]
    return result


class Enum:
    """An enum of the metadata: its name, integer type, whether it is `[Flags]`, and its members as `(name, value)`."""

    def __init__(self, name, integer, flags, members):
        self.name, self.integer, self.flags, self.members = name, integer, flags, members

    def __repr__(self):
        return f'Enum({self.name!r}, {self.integer!r}, flags={self.flags}, {len(self.members)} members)'


def _type_names(tables):
    """The `(namespace, name)` of each `TypeDef` row and each `TypeRef` row, by `(table, row)`."""
    names = {}
    for row in range(tables.count(TYPE_DEF)):
        names[TYPE_DEF, row] = (tables.string(tables.read(TYPE_DEF, row, 2)), tables.string(tables.read(TYPE_DEF, row, 1)))
    for row in range(tables.count(TYPE_REF)):
        names[TYPE_REF, row] = (tables.string(tables.read(TYPE_REF, row, 2)), tables.string(tables.read(TYPE_REF, row, 1)))
    return names


def _flagged_types(tables, names):
    """The `TypeDef` rows that carry the `System.FlagsAttribute` attribute."""
    flagged = set()
    for row in range(tables.count(CUSTOM_ATTRIBUTE)):
        parent_table, parent = _decode(tables.read(CUSTOM_ATTRIBUTE, row, 0), HAS_CUSTOM_ATTRIBUTE)
        if parent_table != TYPE_DEF:
            continue
        kind, constructor = _decode(tables.read(CUSTOM_ATTRIBUTE, row, 1), CUSTOM_ATTRIBUTE_TYPE)
        if kind != MEMBER_REF:
            continue
        owner_table, owner = _decode(tables.read(MEMBER_REF, constructor, 0), MEMBER_REF_PARENT)
        if names.get((owner_table, owner)) == ('System', 'FlagsAttribute'):
            flagged.add(parent)
    return flagged


def _constants(tables):
    """The value of each `Field` row that has one, as an integer: `{field row: value}`."""
    sizes = {0x02: '<?', 0x04: '<b', 0x05: '<B', 0x06: '<h', 0x07: '<H', 0x08: '<i', 0x09: '<I', 0x0A: '<q', 0x0B: '<Q'}
    values = {}
    for row in range(tables.count(CONSTANT)):
        parent_table, parent = _decode(tables.read(CONSTANT, row, 1), HAS_CONSTANT)
        kind = tables.read(CONSTANT, row, 0) & 0xFF
        if parent_table == FIELD and kind in sizes:
            values[parent] = struct.unpack(sizes[kind], tables.blob(tables.read(CONSTANT, row, 2)))[0]
    return values


def enums(data):
    """The enums of the winmd file `data`, by name. A name more than one namespace declares is left out, as it
    names no single enum.

    >>> enums(open('Windows.Win32.winmd', 'rb').read())['ROP_CODE'].members[:1]  # doctest: +SKIP
    [('SRCCOPY', 13369376)]
    """
    tables = Tables(data)
    names = _type_names(tables)
    flagged = _flagged_types(tables, names)
    values = _constants(tables)
    found, repeated = {}, set()
    for row in range(tables.count(TYPE_DEF)):
        base_table, base = _decode(tables.read(TYPE_DEF, row, 3), TYPE_DEF_OR_REF)
        if names.get((base_table, base)) != ('System', 'Enum'):
            continue
        integer, members = None, []
        for field in tables.span(TYPE_DEF, row, 4, FIELD):
            name = tables.string(tables.read(FIELD, field, 1))
            if name == 'value__':
                integer = INTEGERS.get(tables.blob(tables.read(FIELD, field, 2))[1])
            elif field in values:
                members.append((name, values[field]))
        name = names[TYPE_DEF, row][1]
        if name in found:
            repeated.add(name)
        found[name] = Enum(name, integer, row in flagged, members)
    return {name: enum for name, enum in found.items() if name not in repeated and enum.integer}


def booleans(data):
    """The boolean types of the winmd file `data`, by name, each as an `Enum` of its two constants. A boolean is a
    typedef of an integer (a value type whose one field is `Value`) whose constants of its own type are exactly a
    `…FALSE` of 0 and a `…TRUE` that is not 0, as `BOOL` with `FALSE` and `TRUE`.

    >>> booleans(open('Windows.Win32.winmd', 'rb').read())['BOOL'].members  # doctest: +SKIP
    [('FALSE', 0), ('TRUE', 1)]
    """
    tables = Tables(data)
    names = _type_names(tables)
    values = _constants(tables)
    integers = {}
    for row in range(tables.count(TYPE_DEF)):
        base_table, base = _decode(tables.read(TYPE_DEF, row, 3), TYPE_DEF_OR_REF)
        fields = tables.span(TYPE_DEF, row, 4, FIELD)
        if names.get((base_table, base)) != ('System', 'ValueType') or len(fields) != 1:
            continue
        field = fields[0]
        if tables.string(tables.read(FIELD, field, 1)) == 'Value':
            integer = INTEGERS.get(tables.blob(tables.read(FIELD, field, 2))[1])
            if integer:
                integers[names[TYPE_DEF, row]] = integer
    constants = {}
    for field, value in values.items():
        signature = tables.blob(tables.read(FIELD, field, 2))
        if len(signature) < 3 or signature[1] != VALUE_TYPE:
            continue
        coded, _ = _compressed(signature, 2)
        named = names.get((TYPE_DEF_OR_REF[coded & 3], (coded >> 2) - 1))
        if named in integers:
            constants.setdefault(named, {})[tables.string(tables.read(FIELD, field, 1))] = value
    found = {}
    for named, members in constants.items():
        listed = sorted(members.items(), key=lambda member: member[1])
        if len(listed) == 2 and listed[0][0].endswith('FALSE') and listed[0][1] == 0 and listed[1][0].endswith('TRUE'):
            found[named[1]] = Enum(named[1], integers[named], False, listed)
    return found


def _parameter_types(signature, tables, names):
    """The type of each parameter in a method signature, as the `(namespace, name)` of the type it names, or None for
    a type that is not a named value type (an integer, a pointer, a function)."""
    at = 1
    if signature[0] & 0x10:
        _, at = _compressed(signature, at)
    count, at = _compressed(signature, at)

    def one(at):
        kind = signature[at]
        at += 1
        while kind in (REQUIRED, OPTIONAL_MODIFIER):
            _, at = _compressed(signature, at)
            kind = signature[at]
            at += 1
        if kind in (VALUE_TYPE, CLASS):
            coded, at = _compressed(signature, at)
            table, row = TYPE_DEF_OR_REF[coded & 3], (coded >> 2) - 1
            return names.get((table, row)) if kind == VALUE_TYPE else None, at
        if kind == POINTER:
            _, at = one(at)
            return None, at
        if kind == 0x1D:  # a one-dimensional array
            _, at = one(at)
            return None, at
        if kind == 0x14:  # an array of any rank: the element type, the rank, then sizes and lower bounds
            _, at = one(at)
            _, at = _compressed(signature, at)
            for _ in range(2):
                listed, at = _compressed(signature, at)
                for _ in range(listed):
                    _, at = _compressed(signature, at)
            return None, at
        if kind == 0x1B:  # a function pointer: a whole method signature
            at += 1
            inner, at = _compressed(signature, at)
            for _ in range(inner + 1):
                _, at = one(at)
            return None, at
        if kind == 0x15:  # a generic instance
            at += 1
            _, at = _compressed(signature, at)
            arguments, at = _compressed(signature, at)
            for _ in range(arguments):
                _, at = one(at)
            return None, at
        return None, at

    _, at = one(at)
    types = []
    for _ in range(count):
        found, at = one(at)
        types.append(found)
    return types


def parameter_types(data, wanted):
    """The parameters of each function in the winmd file `data` whose type is one of the types named in `wanted`, as
    `{function: {parameter: type}}`. A function more than one type declares keeps only what they all agree on.

    >>> parameter_types(data, {'ROP_CODE', 'BOOL'})['BitBlt']  # doctest: +SKIP
    {'rop': 'ROP_CODE'}
    """
    tables = Tables(data)
    names = _type_names(tables)
    result = {}
    for function, signature, params in _each_function(tables):
        types = _parameter_types(signature, tables, names)
        typed = {}
        for param in params:
            sequence = tables.read(PARAM, param, 1)
            if not 0 < sequence <= len(types) or not types[sequence - 1]:
                continue
            type_name = types[sequence - 1][1]
            if type_name in wanted:
                typed[tables.string(tables.read(PARAM, param, 2))] = type_name
        known = result.get(function)
        result[function] = typed if known is None else {p: t for p, t in known.items() if typed.get(p) == t}
    return result
