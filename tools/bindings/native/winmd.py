"""Reads which parameters of a function a Windows metadata file (`Windows.Win32.winmd`) marks optional.

A winmd file is an ECMA-335 assembly. Only the tables that reach the `Param` table are read: `MethodDef` names a
function and the range of `Param` rows that are its parameters, and a parameter whose `Flags` carry `Optional`
(0x0010) may be left out by the caller.
"""

import struct

OPTIONAL = 0x0010

# The tables that hold a coded index, as the tables its tag selects: 2-bit tags, in tag order.
RESOLUTION_SCOPE = (0x00, 0x1A, 0x23, 0x01)
TYPE_DEF_OR_REF = (0x02, 0x01, 0x1B)

MODULE, TYPE_REF, TYPE_DEF, METHOD_DEF, PARAM = 0x00, 0x01, 0x02, 0x06, 0x08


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


def optional_parameters(data):
    """The optional parameters of each function in the winmd file `data`, as `{function: [parameter, ...]}`.

    A name that more than one type declares keeps only the parameters optional in all of them.

    >>> optional_parameters(open('Windows.Win32.winmd', 'rb').read())['ReadFile']  # doctest: +SKIP
    ['lpBuffer', 'lpNumberOfBytesRead', 'lpOverlapped']
    """
    streams = _metadata_root(data)
    heap_start, _ = streams['#Strings']
    tables_start, _ = streams['#~']
    heap_sizes = data[tables_start + 6]
    valid = struct.unpack_from('<Q', data, tables_start + 8)[0]
    cursor = tables_start + 24
    rows = {}
    for number in range(64):
        if valid >> number & 1:
            rows[number] = struct.unpack_from('<I', data, cursor)[0]
            cursor += 4

    def index(*tables):
        return 4 if max(rows.get(table, 0) for table in tables) >= 1 << 16 else 2

    def coded(tables):
        return 4 if max(rows.get(table, 0) for table in tables) >= 1 << (16 - 2) else 2

    string = 4 if heap_sizes & 1 else 2
    guid = 4 if heap_sizes & 2 else 2
    blob = 4 if heap_sizes & 4 else 2
    layout = {
        MODULE: [2, string, guid, guid, guid],
        TYPE_REF: [coded(RESOLUTION_SCOPE), string, string],
        TYPE_DEF: [4, string, string, coded(TYPE_DEF_OR_REF), index(0x04), index(METHOD_DEF)],
        0x03: [index(0x04)],
        0x04: [2, string, blob],
        0x05: [index(METHOD_DEF)],
        METHOD_DEF: [4, 2, 2, string, blob, index(PARAM)],
        0x07: [index(PARAM)],
        PARAM: [2, 2, string],
    }
    starts = {}
    for number in range(PARAM + 1):
        starts[number] = cursor
        cursor += rows.get(number, 0) * sum(layout[number])

    def read(table, row, column):
        widths = layout[table]
        offset = starts[table] + row * sum(widths) + sum(widths[:column])
        return int.from_bytes(data[offset:offset + widths[column]], 'little')

    def name(offset):
        start = heap_start + offset
        return data[start:data.index(b'\0', start)].decode()

    methods, params = rows.get(METHOD_DEF, 0), rows.get(PARAM, 0)
    result = {}
    for method in range(methods):
        first = read(METHOD_DEF, method, 5) - 1
        last = read(METHOD_DEF, method + 1, 5) - 1 if method + 1 < methods else params
        optional = []
        for param in range(first, last):
            if read(PARAM, param, 1) and read(PARAM, param, 0) & OPTIONAL:
                optional.append(name(read(PARAM, param, 2)))
        function = name(read(METHOD_DEF, method, 3))
        known = result.get(function)
        result[function] = optional if known is None else [p for p in known if p in optional]
    return result
