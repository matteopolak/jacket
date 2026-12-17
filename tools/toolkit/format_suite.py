"""The `format` tests of the JSON Schema Test Suite (MIT), at a pinned commit: lists of strings that a
`date`, `date-time`, `time` or `uuid` value must or must not be, which the Time and Uuid conformance data are made from.

```python
for case in string_cases("format-date.json", "validation of date strings"):
    print(case.text, case.valid)
```
"""
from __future__ import annotations

import json
from dataclasses import dataclass

from toolkit.download import pinned

COMMIT = "b529d5fbf5e200f4723c3a7f895ca1e8aeb07572"
BASE = f"https://raw.githubusercontent.com/json-schema-org/JSON-Schema-Test-Suite/{COMMIT}"
LICENSE_SHA256 = "837402bd25fad9b704265801ca3f92566a98157c1f9a7acd6f446299ba1c305a"
FILES = {
    "format-date-time.json": "c1fcd995153bbc1fc95b12fee0f8e450b3b729fb65a45a521b9958c877fce33a",
    "format-date.json": "91c580eedd88a2391e8c364e337011267cf0492231a8d0d70d60b45b1f1b861e",
    "format-time.json": "884802fae94bb2889fae0ddb7754b5313cb497840ab27fe4c17b6db568fd8a16",
    "format-uuid.json": "3478ea11706f24c39ca2ec6ed9fde49b512427a0a78a5a9efecc611a15918340",
}


@dataclass(frozen=True)
class Case:
    group: str
    description: str
    text: str
    valid: bool


def license_text() -> bytes:
    """The suite's licence, to keep beside any data made from it."""
    return pinned(f"{BASE}/LICENSE", LICENSE_SHA256, f"format-suite/{COMMIT}/LICENSE").read_bytes()


def string_cases(name: str, *groups: str) -> list[Case]:
    """The cases with a string value in the groups of `name` that are described as one of `groups`."""
    path = pinned(f"{BASE}/validation/tests/{name}", FILES[name], f"format-suite/{COMMIT}/{name}")
    suite = json.loads(path.read_text(encoding="utf-8"))
    cases = []
    for group in suite["tests"]:
        if group["description"] not in groups:
            continue
        for test in group["tests"]:
            if isinstance(test["data"], str):
                cases.append(Case(group["description"], test["description"], test["data"], test["valid"]))
    return cases
