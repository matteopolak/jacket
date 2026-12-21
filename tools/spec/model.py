"""The model call used to write sections: Haiku, through the `claude` command line client.

The claim extractor calls Haiku the same way, so writing and extraction share one login; no key is read or
stored here. `Haiku.__call__(system, user)` returns the answer text and adds the call's tokens to `usage`. At
most `MAX_CONCURRENT` calls run at once because the extractor uses the rest.
"""
from __future__ import annotations

import json
import os
import subprocess
import tempfile
import threading
import time

MAX_CONCURRENT = 2
MODEL = "claude-haiku-5-5"
TIMEOUT_S = 900
RETRIES = 4


class AuthError(RuntimeError):
    pass


class Haiku:
    """`call(system, user) -> text`; `usage` counts the calls and their input and output tokens."""

    def __init__(self, scratch: str | None = None, model: str = MODEL):
        self.model = model
        self.scratch = scratch or tempfile.mkdtemp(prefix="jacket-spec-")
        self.usage = {"calls": 0, "input_tokens": 0, "output_tokens": 0}
        self._lock = threading.Lock()

    def __call__(self, system: str, user: str) -> str:
        command = ["claude", "-p", "--model", self.model, "--tools", "", "--system-prompt", system,
                   "--setting-sources", "", "--no-session-persistence", "--disable-slash-commands",
                   "--output-format", "json"]
        message = ""
        for attempt in range(RETRIES):
            run = subprocess.run(command, input=user, capture_output=True, text=True, cwd=self.scratch,
                                 timeout=TIMEOUT_S, encoding="utf-8")
            try:
                answer = json.loads(run.stdout)
            except ValueError:
                answer = None
            if answer and not answer.get("is_error"):
                used = answer.get("usage", {})
                with self._lock:
                    self.usage["calls"] += 1
                    self.usage["input_tokens"] += (used.get("input_tokens", 0) + used.get("cache_read_input_tokens", 0)
                                                   + used.get("cache_creation_input_tokens", 0))
                    self.usage["output_tokens"] += used.get("output_tokens", 0)
                return answer.get("result", "")
            message = str((answer or {}).get("result") or run.stderr[-300:])
            if "Not logged in" in message or "/login" in message:
                raise AuthError(message)
            time.sleep(15 * (attempt + 1))
        raise RuntimeError(f"model call failed: {message[:200]}")


def haiku() -> Haiku:
    """A writer with its own scratch folder under `$TMPDIR`."""
    return Haiku(tempfile.mkdtemp(prefix="jacket-spec-", dir=os.environ.get("TMPDIR")))
