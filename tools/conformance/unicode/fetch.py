#!/usr/bin/env python3
"""Extract the Unicode conformance suites (normalization, text boundaries, line breaking and bidi), and the property files its column width test reads, from the Regex generator's pinned UCD into
`target/unicode-conformance/`, where `stdlib/Extensions/Unicode/tests/conformance.jai` reads them.
`tools/portable/build_portable.py data` runs this too.

Example: python3 tools/conformance/unicode/fetch.py
"""
import argparse
from types import SimpleNamespace
from pathlib import Path
import sys

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from generators.gen_regex_unicode import open_source
from repo_output import output_dir

SUITES = (
    "NormalizationTest.txt", "auxiliary/GraphemeBreakTest.txt", "auxiliary/WordBreakTest.txt", "auxiliary/SentenceBreakTest.txt",
    "auxiliary/LineBreakTest.txt", "BidiTest.txt", "BidiCharacterTest.txt"
)
# Property files the column width test recomputes every code point's width from.
PROPERTY_FILES = ("EastAsianWidth.txt", "emoji/emoji-data.txt", "UnicodeData.txt", "auxiliary/GraphemeBreakProperty.txt")


def write_suites(output: Path = output_dir("unicode-conformance")) -> Path:
    """Write the suites to `output` (downloaded once, then read from the pinned-download cache)."""
    source = open_source(SimpleNamespace(ucd=None, zip=None))
    output.mkdir(parents=True, exist_ok=True)
    for name in SUITES + PROPERTY_FILES:
        (output / name.split('/')[-1]).write_text(source.read(name), encoding="utf-8", newline="\n")
    return output


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=output_dir("unicode-conformance"))
    print(write_suites(parser.parse_args().output))


if __name__ == "__main__":
    main()
