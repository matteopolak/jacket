#!/usr/bin/env python3
"""Writes `target/image-conformance/gif_cases.jai`, which the Image tests insert while they compile: small GIF files covering palette sizes, LZW code-size growth and table
resets, interlacing, local palettes, transparency, every disposal method, clipped frames, skipped
extensions and the loop count, each with the canvas every frame must show. The files are built here
from the GIF89a description (own LZW encoder), independently of the Jai code. When Pillow is
installed the plain cases are also checked against its decoder.

    python3 tools/conformance/image/generate.py   # all three
"""

import random
import struct

import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from repo_output import output_dir


def lzw(indexes, min_code):
    """GIF LZW: variable code sizes from min_code + 1 to 12 bits, packed low bit first, with a
    clear code first and whenever the table is full, and an end code last."""
    clear, end = 1 << min_code, (1 << min_code) + 1
    out, acc, nbits = bytearray(), 0, 0

    def put(code, size):
        nonlocal acc, nbits
        acc |= code << nbits
        nbits += size
        while nbits >= 8:
            out.append(acc & 255)
            acc >>= 8
            nbits -= 8

    table, size = {}, min_code + 1
    next_code = end + 1
    put(clear, size)
    prefix = None
    for value in indexes:
        if prefix is None:
            prefix = value
            continue
        key = (prefix, value)
        if key in table:
            prefix = table[key]
            continue
        put(prefix, size)
        table[key] = next_code
        next_code += 1
        if next_code - 1 == (1 << size) and size < 12:
            size += 1
        if next_code == 4096:
            put(clear, size)
            table, size, next_code = {}, min_code + 1, end + 1
        prefix = value
    if prefix is not None:
        put(prefix, size)
        # The decoder adds an entry after this code too, which may widen the next code.
        if next_code - 1 + 1 == (1 << size) and size < 12 and next_code < 4096:
            size += 1
    put(end, size)
    if nbits:
        out.append(acc & 255)
    return bytes(out)


def sub_blocks(data):
    out = bytearray()
    for i in range(0, len(data), 255):
        chunk = data[i : i + 255]
        out += bytes([len(chunk)]) + chunk
    return bytes(out) + b"\x00"


def palette_bytes(colors, size_bits):
    table = bytearray()
    for i in range(1 << size_bits):
        table += bytes(colors[i] if i < len(colors) else (0, 0, 0))
    return bytes(table)


def bits_for(count):
    bits = 1
    while (1 << bits) < count:
        bits += 1
    return bits


INTERLACE = [(0, 8), (4, 8), (2, 4), (1, 2)]


def interlace_rows(height):
    return [row for start, step in INTERLACE for row in range(start, height, step)]


class Frame:
    def __init__(self, left, top, rows, palette=None, delay=0, disposal=0, transparent=None, interlaced=False,
                 min_code=None):
        self.left, self.top = left, top
        self.rows = rows  # indexes[y][x]
        self.palette = palette
        self.delay, self.disposal, self.transparent = delay, disposal, transparent
        self.interlaced = interlaced
        self.min_code = min_code


def build(width, height, global_palette, frames, loop=None, extras=b"", background=0, min_code=None):
    gbits = bits_for(len(global_palette)) if global_palette else 0
    out = bytearray(b"GIF89a")
    flags = (0x80 | (gbits - 1) | ((gbits - 1) << 4)) if global_palette else 0
    out += struct.pack("<HHBBB", width, height, flags, background, 0)
    if global_palette:
        out += palette_bytes(global_palette, gbits)
    out += extras
    if loop is not None:
        out += b"\x21\xff\x0bNETSCAPE2.0\x03\x01" + struct.pack("<H", loop) + b"\x00"
    for f in frames:
        if f.delay or f.disposal or f.transparent is not None:
            packed = (f.disposal << 2) | (1 if f.transparent is not None else 0)
            out += b"\x21\xf9\x04" + bytes([packed]) + struct.pack("<H", f.delay) + bytes([f.transparent or 0]) + b"\x00"
        h, w = len(f.rows), len(f.rows[0])
        colors = f.palette if f.palette else global_palette
        lbits = bits_for(len(f.palette)) if f.palette else 0
        iflags = (0x80 | (lbits - 1) if f.palette else 0) | (0x40 if f.interlaced else 0)
        out += b"\x2c" + struct.pack("<HHHHB", f.left, f.top, w, h, iflags)
        if f.palette:
            out += palette_bytes(f.palette, lbits)
        order = interlace_rows(h) if f.interlaced else range(h)
        stream = [v for y in order for v in f.rows[y]]
        code = f.min_code or max(2, bits_for(len(colors)))
        out += bytes([code]) + sub_blocks(lzw(stream, code))
    out += b"\x3b"
    return bytes(out)


def expected_canvases(width, height, global_palette, frames):
    canvas = [[(0, 0, 0, 0)] * width for _ in range(height)]
    shown = []
    for f in frames:
        saved = [row[:] for row in canvas] if f.disposal == 3 else None
        colors = f.palette or global_palette
        for y, row in enumerate(f.rows):
            for x, index in enumerate(row):
                px, py = f.left + x, f.top + y
                if px >= width or py >= height or index == f.transparent:
                    continue
                canvas[py][px] = (*colors[index], 255)
        shown.append(bytes(c for row in canvas for px in row for c in px))
        if f.disposal == 2:
            for y in range(len(f.rows)):
                for x in range(len(f.rows[0])):
                    if f.left + x < width and f.top + y < height:
                        canvas[f.top + y][f.left + x] = (0, 0, 0, 0)
        elif f.disposal == 3:
            canvas = saved
    return shown


def write(name, text):
    target = output_dir("image-conformance")
    target.mkdir(parents=True, exist_ok=True)
    (target / name).write_text(text, newline="\n", encoding="utf-8")


def jai_string(data):
    return '"' + "".join(f"\\x{b:02x}" for b in data) + '"'


def main():
    rng = random.Random(11)
    cases = []

    def add(name, width, height, palette, frames, loop=None, extras=b"", min_code=None):
        data = build(width, height, palette, frames, loop, extras)
        canvases = expected_canvases(width, height, palette, frames)
        cases.append((name, data, width, height, -1 if loop is None else loop, [f.delay * 10 for f in frames], b"".join(canvases)))

    red, green, blue, white, black, yellow = (255, 0, 0), (0, 255, 0), (0, 0, 255), (255, 255, 255), (0, 0, 0), (255, 255, 0)
    four = [red, green, blue, white]

    add("single_3x2", 3, 2, four, [Frame(0, 0, [[0, 1, 2], [3, 2, 1]])])
    add("one_color_1x1", 1, 1, [yellow, black], [Frame(0, 0, [[0]])])
    for colors in (2, 16, 256):
        table = [(i * 7 % 256, i * 13 % 256, i * 29 % 256) for i in range(colors)]
        rows = [[rng.randrange(colors) for _ in range(40)] for _ in range(30)]
        add(f"random_{colors}_colors_40x30", 40, 30, table, [Frame(0, 0, rows)])
    # Enough data to fill the 4096-entry table and force clear codes mid-stream.
    table = [(i, 255 - i, i // 2) for i in range(256)]
    rows = [[rng.randrange(256) for _ in range(100)] for _ in range(90)]
    add("table_reset_100x90", 100, 90, table, [Frame(0, 0, rows)])
    rows = [[(x // 4 + y // 4) % 2 for x in range(64)] for y in range(64)]
    add("runs_64x64", 64, 64, [white, black], [Frame(0, 0, rows)])
    add("interlaced_5x11", 5, 11, four, [Frame(0, 0, [[(x + 3 * y) % 4 for x in range(5)] for y in range(11)], interlaced=True)])
    add("interlaced_local_3x3", 3, 3, four, [Frame(0, 0, [[0, 1, 2], [2, 1, 0], [1, 1, 3]], palette=[yellow, black, blue, red], interlaced=True)])
    add("min_code_8_for_4_colors", 3, 3, four, [Frame(0, 0, [[0, 1, 2], [3, 2, 1], [0, 0, 3]], min_code=8)])
    add("no_global_palette", 2, 2, None, [Frame(0, 0, [[0, 1], [1, 0]], palette=[red, blue])])

    # Animation: sub-rectangles, transparency and each disposal method.
    add("animation_disposals", 4, 4, four, [
        Frame(0, 0, [[0] * 4 for _ in range(4)], delay=5),
        Frame(1, 1, [[1, 1], [1, 2]], delay=10, disposal=1, transparent=2),
        Frame(0, 0, [[3, 3], [3, 3]], delay=20, disposal=2),
        Frame(2, 2, [[2, 2], [2, 2]], delay=1, disposal=3),
        Frame(0, 2, [[1, 1, 1, 1]], delay=0),
    ], loop=3)
    add("loop_forever", 2, 1, four, [Frame(0, 0, [[0, 1]], delay=7), Frame(0, 0, [[2, 3]], delay=9)], loop=0)
    add("clipped_frame", 3, 3, four, [Frame(2, 2, [[1, 1, 1], [1, 1, 1], [1, 1, 1]]), Frame(1, 0, [[2, 2, 2, 2, 2]])])
    add("local_palette_per_frame", 2, 2, four, [
        Frame(0, 0, [[0, 1], [1, 0]], palette=[yellow, black], disposal=1),
        Frame(0, 0, [[0, 1], [1, 0]], palette=[blue, white]),
    ])
    skipped = (b"\x21\xfe\x05hello\x00"                       # comment
               b"\x21\xff\x0bXMP DataXMP\x03abc\x00"             # unknown application block
               b"\x21\x01\x0c" + bytes(12) + b"\x04text\x00")    # plain text extension
    add("skipped_extensions", 2, 2, four, [Frame(0, 0, [[0, 1], [2, 3]])], extras=skipped)

    out = ["// Generated by tools/conformance/image/gif_cases.py: do not edit.\n",
           "Gif_Case :: struct {\n    name: string;\n    gif: string;\n    width: s32;\n    height: s32;\n"
           "    loop_count: s32; // -1 when the file has no loop block\n    delays_ms: [] s32;\n"
           "    canvases: string; // the RGBA canvas after each frame, one after another\n}\n\n",
           "GIF_CASES :: Gif_Case.[\n"]
    for name, data, width, height, loop, delays, canvases in cases:
        delay_list = ", ".join(str(d) for d in delays)
        out.append(f'    .{{ "{name}",\n        {jai_string(data)},\n        {width}, {height}, {loop}, s32.[{delay_list}],\n        {jai_string(canvases)} }},\n')
    out.append("];\n")
    write("gif_cases.jai", "".join(out))

    try:
        from PIL import Image
    except ImportError:
        print("Pillow not installed: skipped the cross-check (pip install pillow)")
        return
    import io

    checked = 0
    for name, data, width, height, loop, delays, canvases in cases:
        if name in ("animation_disposals", "clipped_frame", "skipped_extensions"):
            continue
        image = Image.open(io.BytesIO(data))
        for index in range(image.n_frames):
            image.seek(index)
            frame = image.convert("RGBA")
            assert frame.size == (width, height), name
            want = canvases[index * width * height * 4 : (index + 1) * width * height * 4]
            assert frame.tobytes() == want, f"{name} frame {index} differs from Pillow"
        checked += 1
    print(f"cross-checked {checked} files against Pillow")


if __name__ == "__main__":
    main()
