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

from toolkit.test_data import repo_file



@dataclass(frozen=True)
class Case:
    group: str
    description: str
    text: str
    valid: bool


def license_text() -> bytes:
    """The suite's licence, to keep beside any data made from it."""
    return repo_file("json-schema-test-suite", "LICENSE")


def string_cases(name: str, *groups: str) -> list[Case]:
    """The cases with a string value in the groups of `name` that are described as one of `groups`."""
    suite = json.loads(repo_file("json-schema-test-suite", f"validation/tests/{name}").decode("utf-8"))
    cases = []
    for group in suite["tests"]:
        if group["description"] not in groups:
            continue
        for test in group["tests"]:
            if isinstance(test["data"], str):
                cases.append(Case(group["description"], test["description"], test["data"], test["valid"]))
    return cases
