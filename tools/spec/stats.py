"""Print how the claims fall into the sections of the map, to tune `sections.toml`.

    python3 tools/spec/stats.py --claims "$JACKET_SOURCES/claims" --sources "$JACKET_SOURCES" [--show SECTION] [--unassigned]
"""
from __future__ import annotations

import argparse
import sys
from collections import Counter
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from sources import claims as claim_files
from spec import sections


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--claims", type=Path, required=True)
    ap.add_argument("--sources", type=Path, required=True)
    ap.add_argument("--show", help="list the subjects of this section")
    ap.add_argument("--unassigned", action="store_true", help="list the subjects no section takes")
    args = ap.parse_args()
    claims = claim_files.load_claims(args.claims, claim_files.load_dates(args.sources))
    smap = sections.load_map()
    by_section, left_out = sections.assign(claims, smap)
    for section in sections.outline(smap):
        note = "  (internal)" if section.internal else ""
        print(f"{len(by_section.get(section.id, [])):5}  {section.order:2}  {section.id}{note}")
    for why, rows in sorted(left_out.items()):
        print(f"{len(rows):5}      left out: {why}")
    if args.show:
        counts = Counter(c["subject"] for c in by_section[args.show])
        print("; ".join(f"{k}:{v}" for k, v in counts.most_common()))
    if args.unassigned:
        counts = Counter(c["subject"] for c in left_out.get("unassigned", []))
        print("; ".join(f"{k}:{v}" for k, v in counts.most_common()))
    return 0


if __name__ == "__main__":
    sys.exit(main())
