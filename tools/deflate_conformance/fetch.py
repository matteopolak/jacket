#!/usr/bin/env python3
"""Write the inflate conformance cases of Extensions/Deflate (zlib's inf() cases, Go's test streams, streams made with Python's zlib).

The cases go to `target/deflate-conformance/cases.txt`, which
`stdlib/Extensions/Deflate/tests/conformance.jai` reads. `tools/portable/build_portable.py data` runs this too.

Three sources, each with the expected outcome decided by an implementation other than the module's:

- `inf(...)` calls of zlib's own coverage test, `test/infcover.c` at the pinned v1.3.1 commit (zlib licence,
  kept as `LICENSE-zlib`): the malformed streams and header and trailer cases that test exists to reach. Their
  window sizes are widened to the full 32 KiB, as `inflate` has no smaller one, and the outcome comes from
  Python's zlib; where the test's own window size is kept, its expected result is checked against Python's.
- The `huffman-*` streams of Go's `compress/flate` test data (BSD licence, kept as `LICENSE-go`), from the
  source archive the Archive tests already pin. Their `.in` files are the expected output.
- Streams made here with Python's zlib: stored, fixed, dynamic, Huffman-only and run-length blocks at several
  levels, gzip members with every optional header field and several members in a row, then the same streams
  damaged: a changed check value, a cut stream, bytes after the end, a bad header check, a preset dictionary.

A line is `name container outcome input length crc32 adler32`: the container is `raw`, `zlib` or `gzip`; the
outcome is `ok`, or the way `inflate` must fail (`corrupt`, `truncated`, `checksum`, `trailing`, `unsupported`); the
input is hex; the rest describe the expected output of an `ok` case (`-` otherwise).

Example: PYTHONPATH=tools python3 tools/deflate_conformance/fetch.py
"""
from __future__ import annotations

import random
import re
import tarfile
import zlib
from pathlib import Path

from archive_conformance.fetch import SHA256 as GO_SHA256
from archive_conformance.fetch import URL as GO_URL
from repo_output import output_dir
from toolkit.download import pinned

ZLIB_COMMIT = "51b7f2abdade71cd9bb0e7a373ef2610ec6f9daf"
ZLIB_BASE = f"https://raw.githubusercontent.com/madler/zlib/{ZLIB_COMMIT}"
INFCOVER_SHA = "13a0d18d8bca440c4617d88c2236913f53eedebc50e469be472edd4280c697e5"
ZLIB_LICENSE_SHA = "845efc77857d485d91fb3e0b884aaa929368c717ae8186b66fe1ed2495753243"

STRING = r'"(?:[^"\\]|\\.)*"'
INF_CALL = re.compile(
    r"\binf\(\s*((?:" + STRING + r"\s*)+),\s*((?:" + STRING + r"\s*)+),\s*(\d+),\s*(-?\d+),\s*(\d+),\s*(\w+)\s*\);"
)


def concatenated(literals: str) -> str:
    """The text of adjacent C string literals."""
    return "".join(piece[1:-1] for piece in re.findall(STRING, literals))


def outcome(data: bytes, container: str) -> tuple[str, bytes | None]:
    """What an inflate of `data` gives, by Python's zlib: `("ok", output)` or `(kind, None)`.

    A gzip stream is read member after member, as `gzip -d` does, and the output is their concatenation.
    """
    wbits = {"raw": -15, "zlib": 15, "gzip": 31}[container]
    output = b""
    for _ in range(len(data) + 1):
        stream = zlib.decompressobj(wbits)
        try:
            output += stream.decompress(data)
        except zlib.error as error:
            return classify(str(error)), None
        if not stream.eof:
            return "truncated", None
        data = stream.unused_data
        if not data:
            return "ok", output
        if container != "gzip":
            return "trailing", None
    raise AssertionError("every member takes a byte")


def classify(message: str) -> str:
    if "incorrect data check" in message or "incorrect length check" in message:
        return "checksum"
    # A compression method other than 8 and a preset dictionary (zlib's Z_NEED_DICT, error 2) are streams the
    # module does not decode, not damaged ones.
    if "unknown compression method" in message or "Error 2 " in message:
        return "unsupported"
    return "corrupt"


class Cases:
    def __init__(self) -> None:
        self.lines: list[str] = []
        self.names: set[str] = set()

    def add(self, name: str, container: str, data: bytes, expected: tuple[str, bytes | None] | None = None) -> str:
        assert name not in self.names, name
        self.names.add(name)
        kind, output = expected or outcome(data, container)
        if output is None:
            summary = "- - -"
        else:
            summary = f"{len(output)} {zlib.crc32(output):08x} {zlib.adler32(output):08x}"
        self.lines.append(f"{name} {container} {kind} {data.hex() or '-'} {summary}\n")
        return kind


def infcover(cases: Cases) -> None:
    source = pinned(f"{ZLIB_BASE}/test/infcover.c", INFCOVER_SHA, "deflate-conformance/infcover.c").read_text()
    calls = INF_CALL.findall(source)
    assert len(calls) == 26, len(calls)
    for index, (hex_text, what, step, window, length, error) in enumerate(calls):
        if error in ("Z_NEED_DICT", "Z_STREAM_ERROR"):
            continue
        # infcover writes each byte as one or two hex digits between spaces.
        data = bytes(int(token, 16) for token in concatenated(hex_text).split())
        window = int(window)
        if window < 0:
            container = "raw"
        elif window == 31 or (window == 47 and data[:2] == b"\x1f\x8b"):
            container = "gzip"
        else:
            container = "zlib"
        kind, output = outcome(data, container)
        # Where infcover's window is the full one, its first call's result must agree with zlib's.
        if window in (-15, 15, 31, 47) and error in ("Z_STREAM_END", "Z_DATA_ERROR"):
            agrees = (kind == "ok") if error == "Z_STREAM_END" else kind not in ("ok", "truncated", "trailing")
            assert agrees or kind == "trailing", (what, error, kind)
        cases.add(f"infcover-{index:02d}-" + re.sub(r"\W+", "-", concatenated(what).lower()).strip("-"), container, data, (kind, output))


def go_streams(cases: Cases, target: Path) -> None:
    packed = pinned(GO_URL, GO_SHA256, "archive-conformance/go.tar.gz")
    prefix = "go-go1.23.0/src/compress/flate/testdata/"
    with tarfile.open(packed) as archive:
        files = {m.name[len(prefix):]: archive.extractfile(m).read() for m in archive if m.isfile() and m.name.startswith(prefix)}
        (target / "LICENSE-go").write_bytes(archive.extractfile("go-go1.23.0/LICENSE").read())
        gzip_member = archive.extractfile("go-go1.23.0/src/compress/gzip/testdata/issue6550.gz.base64")
        issue = gzip_member.read()
    for name in sorted(files):
        if name.startswith("huffman-") and name.endswith(".golden"):
            stem = name[: -len(".golden")]
            data = files[name]
            # Go writes these as blocks without a final one: the stream decodes to the `.in` file, then ends early.
            assert zlib.decompressobj(-15).decompress(data) == files[stem + ".in"], name
            kind = cases.add(f"go-{stem}", "raw", data)
            assert kind == "truncated", name
    import base64

    cases.add("go-issue6550", "gzip", base64.b64decode(issue))


def inputs() -> dict[str, bytes]:
    rng = random.Random(0xD3F1A7E)
    words = [b"alpha ", b"beta ", b"gamma ", b"delta ", b"the ", b"of ", b"stream ", b"window ", b"\n", b"huffman ", b"block "]
    text = b"".join(rng.choice(words) for _ in range(3000))
    return {
        "empty": b"",
        "byte": b"a",
        "short": b"hello hello hello hello",
        "text": text,
        "random": bytes(rng.getrandbits(8) for _ in range(5000)),
        "zeros": bytes(100_000),
        "run": b"ab" * 40_000,
        "ramp": bytes(i % 251 for i in range(70_000)),
        "mixed": text[:2000] + bytes(rng.getrandbits(8) for _ in range(2000)) + text[2000:3000],
    }


def compress(data: bytes, level: int, strategy: int, wbits: int) -> bytes:
    stream = zlib.compressobj(level, zlib.DEFLATED, wbits, 9, strategy)
    return stream.compress(data) + stream.flush()


def gzip_member(data: bytes, flags: int, level: int = 6) -> bytes:
    """A gzip member with the optional fields `flags` asks for (FHCRC 2, FEXTRA 4, FNAME 8, FCOMMENT 16)."""
    header = bytes([0x1F, 0x8B, 8, flags, 0x78, 0x56, 0x34, 0x12, 0, 3])
    if flags & 4:
        header += (5).to_bytes(2, "little") + b"AB\x01\x00x"
    if flags & 8:
        header += b"name.txt\x00"
    if flags & 16:
        header += b"a comment\x00"
    if flags & 2:
        header += (zlib.crc32(header) & 0xFFFF).to_bytes(2, "little")
    body = compress(data, level, zlib.Z_DEFAULT_STRATEGY, -15)
    return header + body + zlib.crc32(data).to_bytes(4, "little") + (len(data) & 0xFFFFFFFF).to_bytes(4, "little")


def generated(cases: Cases) -> None:
    sources = inputs()
    strategies = {"default": zlib.Z_DEFAULT_STRATEGY, "fixed": zlib.Z_FIXED, "huffman": zlib.Z_HUFFMAN_ONLY, "rle": zlib.Z_RLE, "filtered": zlib.Z_FILTERED}
    for label, data in sources.items():
        for level in (0, 1, 6, 9):
            for strategy_name, strategy in strategies.items():
                if strategy_name != "default" and level not in (1, 9):
                    continue
                for container, wbits in (("raw", -15), ("zlib", 15)):
                    stream = compress(data, level, strategy, wbits)
                    name = f"{label}-{container}-l{level}-{strategy_name}"
                    kind = cases.add(name, container, stream)
                    assert kind == "ok", name
        # The same data in gzip, at three levels.
        for level in (0, 6, 9):
            cases.add(f"{label}-gzip-l{level}", "gzip", gzip_member(data, 0, level))
    # gzip headers with every optional field.
    for flags in range(0, 32, 2):
        if flags & 1:
            continue
        cases.add(f"gzip-header-flags-{flags:02x}", "gzip", gzip_member(sources["text"][:500], flags))
    # Several members, with empty ones between.
    members = [gzip_member(sources["short"], 0), gzip_member(b"", 0), gzip_member(sources["text"][:300], 8), gzip_member(sources["byte"], 0)]
    cases.add("gzip-members-4", "gzip", b"".join(members))
    cases.add("gzip-members-trailing-garbage", "gzip", b"".join(members) + b"junk")
    cases.add("gzip-members-one-bad-crc", "gzip", members[0] + members[2][:-8] + b"\x00\x00\x00\x00" + members[2][-4:] + members[3])

    # Damaged streams.
    stream = compress(sources["text"], 6, zlib.Z_DEFAULT_STRATEGY, 15)
    member = gzip_member(sources["text"], 0)
    raw = compress(sources["text"], 6, zlib.Z_DEFAULT_STRATEGY, -15)
    for at in range(1, 5):
        changed = bytearray(stream)
        changed[-at] ^= 0x55
        cases.add(f"zlib-adler-byte-{at}", "zlib", bytes(changed))
    for at in range(1, 9):
        changed = bytearray(member)
        changed[-at] ^= 0x55
        cases.add(f"gzip-trailer-byte-{at}", "gzip", bytes(changed))
    for container, data in (("raw", raw), ("zlib", stream), ("gzip", member)):
        for fraction in (0, 1, 2, 3, 5, 7, 9):
            cut = len(data) * fraction // 10
            cases.add(f"{container}-cut-{fraction}", container, data[:cut])
        cases.add(f"{container}-cut-last", container, data[:-1])
        # Two bytes: zlib cannot tell a gzip magic is wrong from one, and calls the stream cut short.
        cases.add(f"{container}-trailing-zeros", container, data + b"\x00\x00")
        cases.add(f"{container}-trailing-text", container, data + b"extra")
    for header in (b"\x78\x9d", b"\x79\x9c", b"\x88\x1c", b"\x78\x00", b"\x00\x00", b"\xff\xff"):
        cases.add(f"zlib-header-{header.hex()}", "zlib", header + stream[2:])
    cases.add("zlib-preset-dictionary", "zlib", b"\x78\xbb\x00\x00\x00\x01" + stream[2:])
    for prefix in (b"\x1f\x8b\x07", b"\x1f\x8b\x08\xe0", b"\x1f\x8c\x08", b"\x00\x00"):
        cases.add(f"gzip-header-{prefix.hex()}", "gzip", prefix + member[len(prefix):])
    # Blocks that are invalid by construction.
    for name, bits in {
        "block-type-3": b"\x07",  # BFINAL=1, BTYPE=3
        "stored-bad-nlen": b"\x01\x05\x00\x05\x00hello",
        "stored-short": b"\x01\x05\x00\xfa\xffhel",
        "stored-ok": b"\x01\x05\x00\xfa\xffhello",
        "stored-not-final-then-end": b"\x00\x00\x00\xff\xff",
        "empty-stored-final": b"\x01\x00\x00\xff\xff",
        "fixed-empty": b"\x03\x00",
        "fixed-end-only-nonfinal": b"\x02\x00",
        "distance-before-start": b"\x4b\x04\x42\x00",
    }.items():
        cases.add(f"raw-{name}", "raw", bits)


def fetch() -> Path:
    target = output_dir("deflate-conformance")
    target.mkdir(parents=True, exist_ok=True)
    cases = Cases()
    infcover(cases)
    go_streams(cases, target)
    generated(cases)
    license_text = pinned(f"{ZLIB_BASE}/LICENSE", ZLIB_LICENSE_SHA, "deflate-conformance/LICENSE-zlib").read_bytes()
    (target / "LICENSE-zlib").write_bytes(license_text)
    (target / "cases.txt").write_text("".join(cases.lines), encoding="ascii")
    return target


if __name__ == "__main__":
    print(fetch())
