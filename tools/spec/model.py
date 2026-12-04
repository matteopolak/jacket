"""The model call used to write sections: the extractor's Codex helper.

The extractor lives with the sources, outside the repository (`$JACKET_SOURCES/tools/extract/extract.py`).
`codex_call` loads it and returns its `call_codex(system, user)`, so extraction and writing use one helper, one
login and one retry policy. At most `MAX_CONCURRENT` calls run at once because the extractor uses the rest.
"""
from __future__ import annotations

import importlib.util
import os
import sys
import tempfile
from pathlib import Path
from typing import Callable

MAX_CONCURRENT = 2


def codex_call(sources: Path) -> Callable[[str, str], str]:
    """`call(system, user) -> text` backed by the extractor's Codex helper."""
    path = sources / "tools/extract/extract.py"
    if not path.exists():
        raise SystemExit(f"{path} not found: the writing step reuses the extractor's model helper. "
                         "Point --sources at the sources folder (JACKET_SOURCES).")
    os.environ.setdefault("EXTRACT_SCRATCH", tempfile.mkdtemp(prefix="jacket-spec-"))
    os.environ.setdefault("SRC_ROOT", str(sources))
    spec = importlib.util.spec_from_file_location("jacket_extract", path)
    module = importlib.util.module_from_spec(spec)
    sys.modules["jacket_extract"] = module
    spec.loader.exec_module(module)

    def call(system: str, user: str) -> str:
        return module.call_codex(system, user)[0]

    return call
