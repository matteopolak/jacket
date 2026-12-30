"""GitHub's REST API: one authenticated GET with errors that name the cause.

    get("/repos/o/r/commits/<sha>")    the decoded JSON answer
    run_jobs("o/r", run_id)            the jobs of a workflow run, page by page

`$GITHUB_TOKEN` or `$GH_TOKEN` is sent when set (the unauthenticated rate limit is low).
"""

import json
import os
import urllib.error
from collections.abc import Iterator
from http.client import HTTPException

from toolkit.download import fetch

__all__ = ["LookupFailed", "NotFound", "get", "run_jobs"]

# GitHub builds a page of jobs in about 45 ms for each, with all its steps, and answers 502 after ten seconds: a
# page of 100 takes half of that on a quiet day and does not arrive on a busy one.
JOBS_PER_PAGE = 30


class LookupFailed(Exception):
    """GitHub could not be reached or did not answer as expected."""


class NotFound(LookupFailed):
    """GitHub answered 404."""


def get(path: str, *, timeout: float = 30):
    """The JSON GitHub's API answers for `path` (starting with `/`)."""
    headers = {"Accept": "application/vnd.github+json"}
    token = os.environ.get("GITHUB_TOKEN") or os.environ.get("GH_TOKEN")
    if token:
        headers["Authorization"] = "Bearer " + token
    try:
        return json.loads(fetch("https://api.github.com" + path, timeout=timeout, headers=headers))
    except urllib.error.HTTPError as error:
        if error.code == 404:
            raise NotFound(f"GitHub has no {path}") from error
        hint = " (rate limited: set GITHUB_TOKEN)" if error.code in (403, 429) else ""
        raise LookupFailed(f"GitHub answered {error.code} for {path}{hint}") from error
    except (OSError, HTTPException, ValueError) as error:
        raise LookupFailed(f"could not reach GitHub for {path}: {error}") from error


def run_jobs(repo: str, run_id: int | str) -> Iterator[dict]:
    """The jobs of the latest attempt of workflow run `run_id` of `repo` (owner/name). A caller that stops at the job
    it looks for leaves the pages after it unasked."""
    listed = 0
    page = 1
    while True:
        answer = get(f"/repos/{repo}/actions/runs/{run_id}/jobs?per_page={JOBS_PER_PAGE}&page={page}")
        yield from answer["jobs"]
        listed += len(answer["jobs"])
        # A run can gain jobs between two pages, so an empty page ends the list too.
        if not answer["jobs"] or listed >= answer["total_count"]:
            return
        page += 1
