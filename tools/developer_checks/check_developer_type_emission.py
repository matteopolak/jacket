#!/usr/bin/env python3
"""Type workflow entry point; all prior type/fragment regressions run in private scratch.

The unified runner also verifies canonical bridges and macro values. It retains
native C++ fragment effects, generated Jai consumers, negatives, format and lint.
CARGO_TARGET_DIR selects the actual source-built worker tools; no shared output.
"""

import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from developer_checks.check_developer_public_bridge import main


if __name__ == "__main__":
    main()
