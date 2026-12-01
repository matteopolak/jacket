#!/usr/bin/env python3
"""Produce original MSF fixtures and independent official-tool stream cross-checks."""
import os
from developer_checks import build_developer_bindings
import json
import re
import shutil
from pathlib import Path
from toolkit.host import exe_name
import struct
from developer_checks.dev_common import ROOT, labeled_runner, sha256_bytes, output_dir, WINDOWS_ARCHES


run = labeled_runner('MSF fixture command', expected=None, env=None, timeout=60, stdout=True)


def main():
    llvm = build_developer_bindings.llvm_prefix() / "bin"
    linker = os.environ.get("DEVELOPER_TOOLS_LLD_LINK") or str(llvm / exe_name("lld-link"))
    if not Path(linker).is_file():
        raise RuntimeError(f"MSF native fixtures require official lld-link: {linker} does not exist; "
                           "install LLVM or set DEVELOPER_TOOLS_LLD_LINK to its path")
    page_evidence = {"format": "https://www.llvm.org/docs/PDB/MsfFile.html", "scope": "original native PDB active FPM SDK byte cross-checks; host public-map operations, not target execution or public parser initialization", "fixtures": []}
    for architecture, target in WINDOWS_ARCHES:
        base = output_dir(f"developer-tools-msf-{architecture}")
        run([llvm / "clang", "-target", target, "-g", "-gcodeview", "-O0", "-std=c11",
             "-Wall", "-Wextra", "-Werror", "-c", "stdlib/Debug_Info/tests/driven/msf-native.c",
             "-o", base.with_suffix(".obj")])
        run([linker, "/nodefaultlib", "/entry:original_debug_entry", "/subsystem:console",
             "/debug", "/Brepro", f"/pdb:{base.with_suffix('.pdb')}",
             f"/out:{base.with_suffix('.exe')}", base.with_suffix(".obj")])
        metadata = run([llvm / "llvm-pdbutil", "dump", "-streams", base.with_suffix(".pdb")])
        fpm_dump = run([llvm / "llvm-pdbutil", "bytes", "--fpm", base.with_suffix(".pdb")])
        rows = re.findall(r"^\s*([0-9A-Fa-f]+):\s+([0-9A-Fa-f ]+)\s+\|", fpm_dump, re.MULTILINE)
        fpm = b"".join(bytes.fromhex(row) for _, row in rows)
        pdb = base.with_suffix(".pdb").read_bytes()
        page_size, active_page = struct.unpack_from("<II", pdb, 32)
        if page_size != 4096 or active_page not in (1, 2) or len(fpm) != page_size:
            raise RuntimeError("Extend original SDK FPM cross-check support for this layout")
        cursor = active_page * page_size
        for offset, row in rows:
            if int(offset, 16) != cursor:
                raise RuntimeError("SDK FPM byte offsets are not contiguous")
            cursor += len(bytes.fromhex(row))
        if fpm != pdb[active_page * page_size:(active_page + 1) * page_size]:
            raise RuntimeError("Original FPM bytes differ from official SDK output")
        base.with_suffix(".fpm.bin").write_bytes(fpm)
        page_evidence["fixtures"].append({"architecture": architecture, "active_page": active_page,
            "pdb_sha256": sha256_bytes(pdb), "fpm_sha256": sha256_bytes(fpm),
            "free_bits": sum(byte.bit_count() for byte in fpm), "bits": len(fpm) * 8})
        streams = re.findall(r"Stream\s+(\d+)\s+\(\s*(\d+) bytes\)", metadata)
        if len(streams) < 5 or [int(index) for index, _ in streams] != list(range(len(streams))):
            raise RuntimeError("Official PDB stream metadata is incomplete")
        for index, size in streams:
            destination = output_dir(f"developer-tools-msf-{architecture}-stream-{index}.bin")
            run([llvm / "llvm-pdbutil", "export", f"--stream={index}", f"--out={destination}",
                 base.with_suffix(".pdb")])
            if destination.stat().st_size != int(size):
                raise RuntimeError("Official stream export size differs from metadata")
    # The compiler correctly prevents applications from loading stdlib internals.
    # Stage our NEW source for isolated private-unit evidence; no facade exports.
    shutil.copyfile(ROOT / "stdlib/internal/developer-tools/msf-wire.jai",
                    output_dir("developer-tools-msf-wire.jai"))
    # Original synthetic wire fixture: directory crosses a block boundary,
    # stream zero occupies reversed nonadjacent blocks, other streams are empty.
    block = 4096
    data = bytearray(block * 12)
    magic = b"Microsoft C/C++ MSF 7.00\r\n\x1aDS\x00\x00\x00"
    data[:32] = magic
    directory = struct.pack("<I", 1024) + struct.pack("<1024I", 5000, *([0] * 1023)) + struct.pack("<2I", 10, 8)
    struct.pack_into("<6I", data, 32, block, 1, 12, len(directory), 0, 3)
    struct.pack_into("<2I", data, block * 3, 4, 7)
    data[block * 4:block * 5] = directory[:block]
    data[block * 7:block * 7 + len(directory) - block] = directory[block:]
    data[block:block * 2] = bytes([255]) * block
    for page in [0, 1, 2, 3, 4, 7, 8, 10]:
        data[block + page // 8] &= ~(1 << (page % 8))
    payload = bytes((index * 13 + 7) % 256 for index in range(5000))
    data[block * 10:block * 11] = payload[:block]
    data[block * 8:block * 8 + len(payload) - block] = payload[block:]
    (output_dir("developer-tools-msf-synthetic.bin")).write_bytes(data)
    (output_dir("developer-tools-msf-page-evidence.json")).write_text(json.dumps(page_evidence, indent=2) + "\n")


if __name__ == "__main__":
    main()
