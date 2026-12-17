#!/usr/bin/env python3
"""Write the RFC 3339 date and time text cases of Extensions/Time.

They go to `target/time-text-conformance/cases.txt`, where `stdlib/Extensions/Time/tests/text-conformance.jai` reads them. `tools/portable/build_portable.py data` runs this too.

The cases are the `date`, `date-time` and `time` (hh:mm:ss) lists of the JSON Schema Test Suite (MIT, at a pinned
commit, kept as `LICENSE-json-schema-test-suite`), which follow the grammar of RFC 3339 section 5.6, and the examples
of its section 5.8 (`rfc3339.txt`, pinned, kept as published). A line is `kind valid text seconds nanoseconds
canonical name`: the kind is `date`, `date-time` or `time`, the text is in hex (it may hold any byte), and for a valid
date-time without a leap second the instant it stands for and the text `format` must give for it (UTC, `Z`, a fraction
without trailing zeros), worked out here from the calendar with no library. Other fields are `-`.

Example: PYTHONPATH=tools python3 tools/time_conformance/text_suite.py
"""
from __future__ import annotations

import math
import re
from datetime import date, datetime
from pathlib import Path

from repo_output import output_dir
from toolkit.download import pinned
from toolkit.format_suite import Case, license_text, string_cases

RFC_URL = "https://www.rfc-editor.org/rfc/rfc3339.txt"
RFC_SHA256 = "9ab2b8864a85dca73a88f49b0927bc7bc85f596926e4fd1890905777924e700a"
DATE_TIME = re.compile(r"(\d{4})-(\d\d)-(\d\d)[Tt](\d\d):(\d\d):(\d\d)(?:\.(\d+))?(?:[Zz]|([+-])(\d\d):(\d\d))")
EPOCH = date(1970, 1, 1).toordinal()


def parts(text: str):
    """The fields of a well-formed date-time: the date, the clock, the fraction digits and the offset in seconds."""
    match = DATE_TIME.fullmatch(text)
    year, month, day, hour, minute, second = (int(match.group(i)) for i in range(1, 7))
    offset = 0
    if match.group(8):
        offset = (int(match.group(9)) * 3600 + int(match.group(10)) * 60) * (1 if match.group(8) == "+" else -1)
    return (year, month, day), (hour, minute, second), match.group(7) or "", offset


def is_last_second_of_utc_day(text: str) -> bool:
    """Whether a date-time with second 60 is 23:59:60 UTC, the only place RFC 3339 puts a leap second."""
    _, (hour, minute, _), _, offset = parts(text)
    return (hour * 3600 + minute * 60 + 59 - offset) % 86400 == 86399


def instant(text: str) -> tuple[int, int, str]:
    """The Unix seconds, the nanoseconds and the canonical UTC text of a date-time without a leap second.

    The nanoseconds have the seconds' sign, as `Timestamp` keeps them, and digits of the fraction past the ninth
    are cut off.
    """
    (year, month, day), (hour, minute, second), fraction, offset = parts(text)
    nanoseconds = int(fraction.ljust(9, "0")[:9])
    days = date(year, month, day).toordinal() - EPOCH
    seconds = days * 86400 + hour * 3600 + minute * 60 + second - offset
    if len(fraction) <= 6:
        assert math.floor(datetime.fromisoformat(text.upper()).timestamp()) == seconds, text
    moment = date.fromordinal(EPOCH + seconds // 86400)
    clock = seconds % 86400
    canonical = f"{moment.year:04d}-{moment.month:02d}-{moment.day:02d}T{clock // 3600:02d}:{clock % 3600 // 60:02d}:{clock % 60:02d}"
    if nanoseconds:
        canonical += "." + f"{nanoseconds:09d}".rstrip("0")
    total = seconds * 1_000_000_000 + nanoseconds
    truncated = -(-total // 1_000_000_000) if total < 0 else total // 1_000_000_000
    return truncated, total - truncated * 1_000_000_000, canonical + "Z"


def line(kind: str, case: Case, name: str) -> str:
    """The line of `case`, or nothing when only a table of the published leap seconds could decide it."""
    seconds = nanoseconds = canonical = "-"
    if kind == "date-time":
        leap = DATE_TIME.fullmatch(case.text) and parts(case.text)[1][2] == 60
        if leap:
            # A leap second is valid exactly at 23:59:60 UTC. The suite also calls one invalid when UTC had none
            # that day, which no code without the table can know; those cases are left out.
            if case.valid:
                assert is_last_second_of_utc_day(case.text), case.text
            elif is_last_second_of_utc_day(case.text):
                return ""
        elif case.valid:
            found = instant(case.text)
            seconds, nanoseconds, canonical = str(found[0]), str(found[1]), found[2]
    safe = name.replace(" ", "_").encode("ascii", "replace").decode()
    return f"{kind} {int(case.valid)} {case.text.encode().hex() or '-'} {seconds} {nanoseconds} {canonical} {safe}\n"


def rfc_examples() -> list[Case]:
    text = pinned(RFC_URL, RFC_SHA256, "time-text-conformance/rfc3339.txt").read_text(encoding="utf-8").replace("\r\n", "\n")
    section = text[text.index("\n5.8. Examples\n") :]
    section = section[: section.index("\n6. References")]
    found = re.findall(r"\n      (\d{4}-\d\d-\d\dT[0-9:.]+(?:Z|[+-]\d\d:\d\d))\n", section)
    assert len(found) == 5, found
    return [Case("rfc3339 5.8", f"example {n + 1}", example, True) for n, example in enumerate(found)]


def fetch() -> Path:
    target = output_dir("time-text-conformance")
    target.mkdir(parents=True, exist_ok=True)
    lines = []
    for case in string_cases("format-date.json", "validation of date strings"):
        lines.append(line("date", case, case.description))
    for case in string_cases("format-date-time.json", "validation of date-time strings", "validation of date-time leap seconds"):
        lines.append(line("date-time", case, case.description))
    for case in rfc_examples():
        lines.append(line("date-time", case, f"RFC 3339 section 5.8 {case.description}"))
    for case in string_cases("format-time.json", "validation of time strings (hh:mm:ss)"):
        lines.append(line("time", case, case.description))
    (target / "cases.txt").write_text("".join(lines), encoding="ascii")
    (target / "LICENSE-json-schema-test-suite").write_bytes(license_text())
    (target / "rfc3339.txt").write_bytes(pinned(RFC_URL, RFC_SHA256, "time-text-conformance/rfc3339.txt").read_bytes())
    return target


if __name__ == "__main__":
    print(fetch())
