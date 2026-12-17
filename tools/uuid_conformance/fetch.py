#!/usr/bin/env python3
"""Fetch RFC 9562 and write its UUID examples, with the UUID strings of the JSON Schema Test Suite.

They go to `target/uuid-conformance/`, where `stdlib/Extensions/Uuid/tests/conformance.jai` reads them. `tools/portable/build_portable.py data` runs this too.

`rfc9562.txt` is the RFC as published (pinned by digest; RFCs may be copied whole, see its copyright notice).
`vectors.txt` is read from it, one line per example:

- `uuid TEXT VERSION VARIANT`: a UUID of Appendix A (versions 1 and 3 to 7) or B (version 8), with the version
  and variant bits its field table gives, or one the RFC names (the example of Figure 1, nil and max);
- `name VERSION NAMESPACE NAME UUID`: the UUID version 3 or 5 of a name, from the namespace table and the
  examples' `Namespace (DNS)` and `Name` lines;
- `number TEXT DECIMAL`: the UUID of Figure 1 as the unsigned integer of Figure 3, and as the bits of Figure 2.

`format-cases.txt` has the strings the JSON Schema Test Suite (MIT, at a pinned commit, kept as
`LICENSE-json-schema-test-suite`) lists as valid and invalid `uuid` values, as `valid hex-text description`. The
`urn:uuid:` and braced forms it calls invalid are notations the module reads on purpose, so they are left out.

Example: PYTHONPATH=tools python3 tools/uuid_conformance/fetch.py
"""
from __future__ import annotations

import re
from pathlib import Path

from repo_output import output_dir
from toolkit.download import pinned
from toolkit.format_suite import license_text, string_cases

URL = "https://www.rfc-editor.org/rfc/rfc9562.txt"
SHA256 = "041870106b8701d9fa9261dcbc1679a6b7ab18cb179b37b69d7232431eac8042"
UUID = r"[0-9A-Fa-f]{8}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{12}"


def variant_of(uuid: str) -> str:
    """The variant of Table 1 of the RFC: the most significant bits of the first byte of the clock sequence."""
    bits = format(int(uuid[19:21], 16), "08b")
    return "NCS" if bits[0] == "0" else "RFC" if bits[1] == "0" else "MICROSOFT" if bits[2] == "0" else "FUTURE"


def lines_of(text: str) -> list[str]:
    return [line for line in text.splitlines() if not line.startswith("\f")]


def vectors(text: str) -> list[str]:
    out = []
    # `A.1.  Example of a UUIDv1 Value` ... `final: UUID`, with the `var` row of the field table between.
    sections = re.split(r"\n(?=(?:A|B)\.\d+\.  Example of a UUIDv\d)", text)
    for section in sections[1:]:
        version = re.match(r"(?:A|B)\.\d+\.  Example of a UUIDv(\d)", section).group(1)
        final = re.search(r"final: (%s)" % UUID, section).group(1)
        variant = re.search(r"\n   var\s+2\s+0b(\d+)", section).group(1)
        assert variant == "10", variant
        assert final[14] == version, (version, final)
        out.append(f"uuid {final} {version} {variant_of(final)}\n")
        names = re.search(r"Namespace \(DNS\):\s+(%s)\n\s+Name:\s+(\S+)" % UUID, section)
        if names and version in "35":
            out.append(f"name {version} {names.group(1)} {names.group(2)} {final}\n")
    assert len(out) >= 8
    figure = re.search(r"\n   (%s)\n\n\s+Figure 1: Example String UUID Format" % UUID, text).group(1)
    out.append(f"uuid {figure} 1 {variant_of(figure)}\n")
    for kind, row in (("nil", "0" * 8), ("max", "F" * 8)):
        found = re.search(r"\n   (%s-%s-%s-%s-%s)\n" % ((row, row[:4], row[:4], row[:4], row[0] * 12)), text)
        assert found, kind
        out.append(f"uuid {found.group(1)} {0 if kind == 'nil' else 15} {variant_of(found.group(1))}\n")
    decimal = re.search(r"\n   (\d{30,})\n\n\s+Figure 3", text).group(1)
    binary = "".join(re.findall(r"\n   ([01]{30,})\\?(?=\n)", text))
    assert int(binary, 2) == int(decimal) and f"{int(decimal):032x}" == figure.replace("-", ""), (binary, decimal)
    out.append(f"number {figure} {decimal}\n")
    # Namespace IDs of Table 3, used for the names of the examples.
    for namespace, uuid in re.findall(r"\n   \|(DNS|URL|OID|X500)\s*\|(%s)\|" % UUID, text):
        out.append(f"namespace {namespace} {uuid}\n")
    return out


def fetch() -> Path:
    target = output_dir("uuid-conformance")
    target.mkdir(parents=True, exist_ok=True)
    source = pinned(URL, SHA256, "uuid-conformance/rfc9562.txt")
    text = source.read_text(encoding="utf-8")
    (target / "rfc9562.txt").write_bytes(source.read_bytes())
    (target / "vectors.txt").write_text("".join(vectors(text)), encoding="ascii")
    cases = []
    for case in string_cases("format-uuid.json", "uuid format"):
        if case.text.startswith("urn:uuid:") or (case.text.startswith("{") and case.text.endswith("}")):
            continue
        name = case.description.replace(" ", "_").encode("ascii", "replace").decode()
        cases.append(f"{int(case.valid)} {case.text.encode().hex()} {name}\n")
    (target / "format-cases.txt").write_text("".join(cases), encoding="ascii")
    (target / "LICENSE-json-schema-test-suite").write_bytes(license_text())
    return target


if __name__ == "__main__":
    print(fetch())
