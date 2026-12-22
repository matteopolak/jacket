#!/usr/bin/env python3
"""Writes `target/image-conformance/ico_cases.jai`, which the Image tests insert while they compile: small ICO files covering palette (1, 4 and 8 bit) and BI_BITFIELDS
bitmaps, each with the RGBA pixels a decoder must return. The files are built here from the
ICO and DIB format descriptions, independently of the Jai code.

    python3 tools/conformance/image/generate.py   # all three
"""

import struct

import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from repo_output import output_dir


def scale(value, bits):
    """A `bits`-wide channel value as 0..255, rounded."""
    top = (1 << bits) - 1
    return (value * 255 + top // 2) // top


def mask_rows(width, height, transparent):
    """The AND mask, bottom row first, 32-bit aligned rows; `transparent(x, y)` with y from the top."""
    stride = (width + 31) // 32 * 4
    rows = []
    for y in range(height - 1, -1, -1):
        row = bytearray(stride)
        for x in range(width):
            if transparent(x, y):
                row[x // 8] |= 0x80 >> (x % 8)
        rows.append(bytes(row))
    return b"".join(rows)


def dib_header(width, height, bits, compression, colors=0):
    return struct.pack("<IiiHHIIiiII", 40, width, height * 2, 1, bits, compression, 0, 0, 0, colors, 0)


def ico(*payloads):
    """An ICO holding `payloads` as (width, height, bits, bytes) entries."""
    out = struct.pack("<HHH", 0, 1, len(payloads))
    offset = 6 + 16 * len(payloads)
    for width, height, bits, body in payloads:
        out += struct.pack("<BBBBHHII", width % 256, height % 256, 0, 0, 1, bits, len(body), offset)
        offset += len(body)
    return out + b"".join(body for *_, body in payloads)


def palette_entry(width, height, bits, colors, indexes, transparent, used=None):
    """A palette DIB entry and its expected RGBA. `indexes[y][x]`, `colors` as (r, g, b)."""
    count = used if used is not None else 1 << bits
    table = b"".join(bytes([b, g, r, 0]) for r, g, b in colors) + bytes(4 * (count - len(colors)))
    stride = (width * bits + 31) // 32 * 32 // 8
    pixels = bytearray()
    for y in range(height - 1, -1, -1):
        row = bytearray(stride)
        for x in range(width):
            bit = x * bits
            row[bit // 8] |= indexes[y][x] << (8 - bits - bit % 8)
        pixels += row
    body = dib_header(width, height, bits, 0, used or 0) + table + bytes(pixels) + mask_rows(width, height, transparent)
    expected = bytearray()
    for y in range(height):
        for x in range(width):
            if transparent(x, y):
                expected += bytes([colors[indexes[y][x]][0], colors[indexes[y][x]][1], colors[indexes[y][x]][2], 0])
            else:
                expected += bytes([*colors[indexes[y][x]], 255])
    return (width, height, bits, body), bytes(expected)


def bitfield_entry(width, height, bits, masks, pixel, transparent=lambda x, y: False):
    """A BI_BITFIELDS DIB entry; `pixel(x, y)` returns the packed value. Expected pixels extract each
    channel with its mask, as the format description says, and scale it to 8 bits."""
    stride = (width * bits + 31) // 32 * 4
    pixels = bytearray()
    for y in range(height - 1, -1, -1):
        row = bytearray(stride)
        for x in range(width):
            row[x * bits // 8 : (x + 1) * bits // 8] = pixel(x, y).to_bytes(bits // 8, "little")
        pixels += row
    if len(masks) == 3:
        # BITMAPINFOHEADER: the three colour masks follow the 40-byte header.
        head = dib_header(width, height, bits, 3) + struct.pack("<III", *masks)
    else:
        # BITMAPV4HEADER: the four masks sit inside a 108-byte header.
        head = bytearray(dib_header(width, height, bits, 3) + struct.pack("<IIII", *masks) + bytes(52))
        head[0:4] = struct.pack("<I", 108)
        head = bytes(head)
    body = head + bytes(pixels)
    body += mask_rows(width, height, transparent)
    expected = bytearray()
    for y in range(height):
        for x in range(width):
            value = pixel(x, y)
            channels = []
            for mask in masks:
                if mask == 0:
                    channels.append(None)
                    continue
                shift = (mask & -mask).bit_length() - 1
                size = (mask >> shift).bit_length()
                channels.append(scale((value & mask) >> shift, size))
            alpha = channels[3] if len(masks) > 3 else 255
            expected += bytes([channels[0], channels[1], channels[2], 0 if transparent(x, y) else alpha])
    return (width, height, bits, body), bytes(expected)


def write(name, text):
    target = output_dir("image-conformance")
    target.mkdir(parents=True, exist_ok=True)
    (target / name).write_text(text, newline="\n", encoding="utf-8")


def jai_string(data):
    return '"' + "".join(f"\\x{b:02x}" for b in data) + '"'


def main():
    cases = []

    def add(name, entries, width, height, expected, entry=-1):
        """`entry` is the index the decoder is asked for (-1: the best entry)."""
        cases.append((name, ico(*entries), width, height, expected, entry))

    palette = [(255, 0, 0), (0, 255, 0), (0, 0, 255), (255, 255, 0), (0, 255, 255), (255, 0, 255), (128, 128, 128), (10, 20, 30)]

    # 1 bit: 10 pixels wide, so rows are padded; one hole in the AND mask.
    grid = [[(x + y) % 2 for x in range(10)] for y in range(4)]
    e, px = palette_entry(10, 4, 1, palette[:2], grid, lambda x, y: (x, y) == (3, 1))
    add("palette1_10x4", [e], 10, 4, px)
    # 4 bit: 7 pixels wide, a full 16-entry table, shorter table use declared by colors-used.
    grid = [[(x * 3 + y) % 16 for x in range(7)] for y in range(5)]
    table = [((i * 17) % 256, (i * 40) % 256, (255 - i * 9) % 256) for i in range(16)]
    e, px = palette_entry(7, 5, 4, table, grid, lambda x, y: y == 4 and x < 3)
    add("palette4_7x5", [e], 7, 5, px)
    grid = [[(x + 2 * y) % 5 for x in range(6)] for y in range(3)]
    e, px = palette_entry(6, 3, 4, palette[:5], grid, lambda x, y: False, used=5)
    add("palette4_used5_6x3", [e], 6, 3, px)
    # 8 bit: a table shorter than 256 entries, 5 pixels wide.
    grid = [[(x * 5 + y * 2) % 8 for x in range(5)] for y in range(6)]
    e, px = palette_entry(5, 6, 8, palette, grid, lambda x, y: x == 4, used=8)
    add("palette8_used8_5x6", [e], 5, 6, px)
    table = [(i, 255 - i, (i * 7) % 256) for i in range(256)]
    grid = [[(x * 16 + y) % 256 for x in range(16)] for y in range(16)]
    e, px = palette_entry(16, 16, 8, table, grid, lambda x, y: False)
    add("palette8_full_16x16", [e], 16, 16, px)

    # BI_BITFIELDS: 565, 555 as an explicit mask, and 32 bit with the colour order reversed and with alpha.
    def p565(x, y):
        return ((x * 31 // 5) << 11) | ((y * 63 // 3) << 5) | ((x + y) % 32)

    e, px = bitfield_entry(6, 4, 16, (0xF800, 0x07E0, 0x001F), p565, lambda x, y: x == 0 and y == 0)
    add("bitfields565_6x4", [e], 6, 4, px)

    def p444(x, y):
        return ((x % 16) << 8) | ((y * 5 % 16) << 4) | ((x * y) % 16) | (((x + y) % 16) << 12)

    e, px = bitfield_entry(4, 4, 16, (0x0F00, 0x00F0, 0x000F, 0xF000), p444)
    add("bitfields4444_4x4", [e], 4, 4, px)

    def p32(x, y):
        return (((x * 40) % 256) << 24) | (((y * 60) % 256) << 16) | (((x + y) * 20 % 256) << 8) | ((x * 50 + y * 30) % 256)

    # Masks name the channels: red is the top byte here, alpha the low byte.
    e, px = bitfield_entry(5, 3, 32, (0xFF000000, 0x00FF0000, 0x0000FF00, 0x000000FF), p32)
    add("bitfields32_rgba_5x3", [e], 5, 3, px)
    e, px = bitfield_entry(3, 3, 32, (0x00FF0000, 0x0000FF00, 0x000000FF), lambda x, y: (x * 30 << 16) | (y * 40 << 8) | 7)
    add("bitfields32_noalpha_3x3", [e], 3, 3, px)
    # Ten-bit channels (A2R10G10B10).

    def p1010102(x, y):
        return ((x * 200 % 1024) << 20) | ((y * 300 % 1024) << 10) | ((x * y * 17) % 1024) | (3 << 30)

    e, px = bitfield_entry(4, 2, 32, (0x3FF00000, 0x000FFC00, 0x000003FF, 0xC0000000), p1010102)
    add("bitfields32_a2r10g10b10_4x2", [e], 4, 2, px)

    # A file with a broken largest entry must decode its next size, but an explicit index must not.
    good, good_px = palette_entry(4, 4, 8, palette, [[(x + y) % 8 for x in range(4)] for y in range(4)], lambda x, y: False, used=8)
    broken = (8, 8, 8, dib_header(8, 8, 8, 1) + bytes(64))  # RLE8 compression is not supported
    add("fallback_next_size", [good, broken], 4, 4, good_px)
    add("explicit_entry_no_fallback", [good, broken], 0, 0, b"", entry=1)
    truncated = (16, 16, 8, dib_header(16, 16, 8, 0, 256)[:30])
    add("fallback_skips_two", [good, broken, truncated], 4, 4, good_px)
    add("all_entries_broken", [broken, truncated], 0, 0, b"")
    # A palette index past the table is damage, not a colour.
    bad_index, _ = palette_entry(2, 2, 8, palette[:2], [[0, 1], [1, 0]], lambda x, y: False, used=2)
    patched = bytearray(bad_index[3])
    patched[40 + 8] = 5  # first stored pixel
    add("palette_index_out_of_range", [(2, 2, 8, bytes(patched))], 0, 0, b"")

    out = ["// Generated by tools/conformance/image/ico_cases.py: do not edit.\n",
           "Ico_Case :: struct {\n    name: string;\n    ico: string;\n    width: s32;\n    height: s32;\n    expected: string; // RGBA8, empty when decoding must fail\n    entry: s64; // -1 decodes the best entry\n}\n\n",
           "ICO_CASES :: Ico_Case.[\n"]
    for name, data, width, height, expected, entry in cases:
        out.append(f'    .{{ "{name}",\n        {jai_string(data)},\n        {width}, {height},\n        {jai_string(expected)}, {entry} }},\n')
    out.append("];\n")
    write("ico_cases.jai", "".join(out))


if __name__ == "__main__":
    main()
