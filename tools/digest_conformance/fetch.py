#!/usr/bin/env python3
"""Fetch the published test vectors of Extensions/Digest (NIST SHA, reveng CRC catalogue, xxHash sanity values).

They go to `target/digest-conformance/`, where the `conformance` tests of `stdlib/Extensions/Digest/tests` read them.
`tools/portable/build_portable.py data` runs this too.

- `sha/*.rsp`: NIST's CAVP byte-oriented SHA test vectors (`shabytetestvectors.zip`: short and long messages and
  the Monte Carlo test, for SHA-1, SHA-224, SHA-256, SHA-384, SHA-512 and SHA-512/256), a work of the US
  government, unchanged, with its `Readme.txt`.
- `crc-catalogue.txt`: every entry of the reveng CRC catalogue (`name width poly init refin refout xorout
  check`), read from the catalogue page. Each entry's check value is recomputed here from its parameters first, so
  a changed page or a misread entry stops the run. `crc-vectors.txt` has the CRC-32/ISO-HDLC and CRC-32/ISCSI of
  many inputs from that parametrized CRC (ISO-HDLC also agrees with `zlib.crc32`), and Adler-32 from `zlib`.
- `xxhash.txt`: the tables of the `sanity_test_vectors.h` of xxHash's tests at the pinned v0.8.3 commit, as `kind length
  seed result` (XXH32, XXH64 and XXH3 with a zero seed), with the repository's `LICENSE-xxhash`.

Example: PYTHONPATH=tools python3 tools/digest_conformance/fetch.py
"""
from __future__ import annotations

import random
import re
import zlib
import zipfile
from pathlib import Path

from repo_output import output_dir
from toolkit.download import pinned

NIST_URL = "https://csrc.nist.gov/CSRC/media/Projects/Cryptographic-Algorithm-Validation-Program/documents/shs/shabytetestvectors.zip"
NIST_SHA256 = "929ef80b7b3418aca026643f6f248815913b60e01741a44bba9e118067f4c9b8"
SHA_FILES = ("SHA1", "SHA224", "SHA256", "SHA384", "SHA512", "SHA512_256")

REVENG_URL = "https://reveng.sourceforge.io/crc-catalogue/all.htm"
REVENG_SHA256 = "18b47f524998ae38890ed5f83d2feb17fa97a0130aff1df2b1af7e29ed269e5d"
# The catalogue entries Digest implements, and the name of each in the tests.
IMPLEMENTED = ("CRC-32/ISO-HDLC", "CRC-32/ISCSI")

XXHASH_COMMIT = "e626a72bc2321cd320e953a0ccf1584cad60f363"
XXHASH_BASE = f"https://raw.githubusercontent.com/Cyan4973/xxHash/{XXHASH_COMMIT}"
XXHASH_VECTORS_SHA256 = "e81b5f30744714293c511110b0b6f538516d9432153d8a1cb7dc0d8a73589af7"
XXHASH_LICENSE_SHA256 = "6ffedbc0f7878612d2b23589f1ff2ab15633e1df7963a5d9fc750ec5500c7e7a"

ENTRY = re.compile(
    r'<CODE>width=(\d+)\s+poly=0x([0-9a-f]+)\s+init=0x([0-9a-f]+)\s+refin=(true|false)\s+refout=(true|false)\s+'
    r'xorout=0x([0-9a-f]+)\s+check=0x([0-9a-f]+)\s+residue=0x[0-9a-f]+\s+name="([^"]+)"</CODE>'
)


def reflect(value: int, width: int) -> int:
    return int(format(value, f"0{width}b")[::-1], 2)


def crc(data: bytes, width: int, poly: int, init: int, refin: bool, refout: bool, xorout: int) -> int:
    """The CRC of `data` by the Rocksoft model, bit by bit."""
    mask = (1 << width) - 1
    register = init
    for byte in data:
        if refin:
            byte = reflect(byte, 8)
        for shift in range(7, -1, -1):
            feedback = ((register >> (width - 1)) ^ (byte >> shift)) & 1
            register = (register << 1) & mask
            if feedback:
                register ^= poly
    if refout:
        register = reflect(register, width)
    return register ^ xorout


def catalogue() -> list[tuple]:
    page = pinned(REVENG_URL, REVENG_SHA256, "digest-conformance/crc-catalogue.htm").read_text(encoding="utf-8")
    entries = []
    for width, poly, init, refin, refout, xorout, check, name in ENTRY.findall(page):
        entry = (name, int(width), int(poly, 16), int(init, 16), refin == "true", refout == "true", int(xorout, 16), int(check, 16))
        _, w, p, i, rin, rout, x, expected = entry
        assert crc(b"123456789", w, p, i, rin, rout, x) == expected, name
        entries.append(entry)
    assert len(entries) >= 100 and all(name in {e[0] for e in entries} for name in IMPLEMENTED), len(entries)
    return entries


def crc_inputs() -> list[bytes]:
    rng = random.Random(0xC4C)
    lengths = list(range(0, 70)) + [127, 128, 129, 255, 256, 257, 1000, 4096, 10007]
    inputs = [bytes(rng.getrandbits(8) for _ in range(n)) for n in lengths]
    inputs += [bytes(n) for n in (1, 7, 8, 9, 100, 5000)] + [b"\xff" * n for n in (1, 9, 100)] + [b"123456789"]
    return inputs


def crc_vectors(entries: list[tuple]) -> list[str]:
    chosen = {e[0]: e for e in entries if e[0] in IMPLEMENTED}
    lines = []
    for data in crc_inputs():
        for name, (_, w, p, i, rin, rout, x, _) in chosen.items():
            value = crc(data, w, p, i, rin, rout, x)
            if name == "CRC-32/ISO-HDLC":
                assert value == zlib.crc32(data), len(data)
            lines.append(f"{name} {data.hex() or '-'} {value:08x}\n")
        lines.append(f"ADLER-32 {data.hex() or '-'} {zlib.adler32(data):08x}\n")
    return lines


def xxhash_vectors(header: str) -> list[str]:
    lines = []
    for kind, table, zero_seed_only in (("xxh32", "XXH32", False), ("xxh64", "XXH64", False), ("xxh3", "XXH3", True)):
        body = re.search(r"XSUM_%s_testdata\[\] = \{(.*?)\n\};" % table, header, re.S).group(1)
        for length, seed, result in re.findall(r"\{\s*(\d+),\s*0x([0-9A-F]+)U(?:LL)?,\s*0x([0-9A-F]+)U(?:LL)?\s*\},\s*/\*", body):
            if zero_seed_only and int(seed, 16) != 0:
                continue
            lines.append(f"{kind} {length} {seed.lower()} {result.lower()}\n")
    return lines


def fetch() -> Path:
    target = output_dir("digest-conformance")
    (target / "sha").mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(pinned(NIST_URL, NIST_SHA256, "digest-conformance/shabytetestvectors.zip")) as archive:
        wanted = {f"shabytetestvectors/{name}{kind}.rsp" for name in SHA_FILES for kind in ("ShortMsg", "LongMsg", "Monte")}
        for member in archive.namelist():
            if member in wanted or member == "shabytetestvectors/Readme.txt":
                (target / "sha" / Path(member).name).write_bytes(archive.read(member))
    entries = catalogue()
    (target / "crc-catalogue.txt").write_text(
        "".join(f"{n} {w} {p:x} {i:x} {int(a)} {int(b)} {x:x} {c:x}\n" for n, w, p, i, a, b, x, c in entries), encoding="ascii"
    )
    (target / "crc-vectors.txt").write_text("".join(crc_vectors(entries)), encoding="ascii")
    header = pinned(f"{XXHASH_BASE}/tests/sanity_test_vectors.h", XXHASH_VECTORS_SHA256, "digest-conformance/sanity_test_vectors.h").read_text()
    (target / "xxhash.txt").write_text("".join(xxhash_vectors(header)), encoding="ascii")
    (target / "LICENSE-xxhash").write_bytes(pinned(f"{XXHASH_BASE}/LICENSE", XXHASH_LICENSE_SHA256, "digest-conformance/LICENSE-xxhash").read_bytes())
    return target


if __name__ == "__main__":
    print(fetch())
