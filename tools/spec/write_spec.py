#!/usr/bin/env python3
"""Draft pages of the language spec from the extracted, cited claims.

The pages of docs/spec are edited by hand. The drafts go to target/spec-drafts, to take new rules from.

    python3 tools/spec/write_spec.py [--claims DIR] [--sources DIR] [--only ID,ID] [--force] [--dry-run]

Steps, each on what the previous one left:

1. Load the claims (tools/sources/claims.py) with dates filled in, and give every claim a key (tools/sources/media.py).
   After the pages are written, docs/sources lists every source they cite, in addition to the ones it lists already.
2. Give each claim a section by the map in `sections.toml`. Module API claims, low-confidence claims and exact
   repeats are left out.
3. Hash each section's claim set. A section is written again only when its hash differs from the one in
   `state.json` (or with `--force`).
4. Ask Haiku (through the `claude` client, at most two calls at once) to write the section from its claims
   alone, following `prompt.md`.
5. Check the answer (`check.py`). A section that fails is asked again with the problems listed, up to
   `--attempts` times; one that still fails keeps its old page and its old hash, so the next run tries it again.
6. Ask Haiku again to merge the draft (`merge_prompt.md`): sentences that state one rule become one, usage trivia
   goes, rules are ordered from form to errors. The merged page goes through the same checks and must keep a quarter
   of the rules. A merge that fails keeps the draft and is tried again next run. A merged section is not merged
   again until `merge_prompt.md` changes, so a changed prompt re-merges the existing pages without rewriting them.
7. Write one draft per section into the folder of its group in `index.toml` (`<out>/<group>/<section>.md`), with
   its citations as numbered references (`rule.[1]` and `[1]: @key h:mm:ss` at the end), and save the state. The model
   writes and reads `[@key, h:mm:ss]` after each sentence; only the stored page is numbered.

`--sources` and `--claims` default to `$JACKET_SOURCES` and its `claims` folder. `--dry-run` assigns and prints
what would be written without calling the model.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import sys
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass, field
from pathlib import Path
from typing import Callable

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from repo_output import output_dir
from sources import claims as claim_files
from sources import media
from spec import check, model, sections
from toolkit.repo import ROOT
from toolkit.specdoc.citations import to_inline, to_numbered
from toolkit.specdoc.spec import page_folders

HERE = Path(__file__).parent
STATE_PATH = HERE / "state.json"
PROMPT_PATH = HERE / "prompt.md"
MERGE_PROMPT_PATH = HERE / "merge_prompt.md"
OUT = output_dir("spec-drafts")
INDEX_PATH = HERE / "index.toml"
MAX_CLAIMS = 200


@dataclass
class Outcome:
    body: str = ""
    dropped: dict[str, str] = field(default_factory=dict)
    result: check.Result | None = None
    problems: list[str] = field(default_factory=list)
    attempts: int = 0


def stamp(start: str) -> str:
    """`h:mm:ss` of a claim's start time."""
    seconds = check.seconds(start if start.count(":") == 2 else "0:" + start)
    return f"{seconds // 3600}:{seconds % 3600 // 60:02}:{seconds % 60:02}"


def citation_of(claim: dict) -> str:
    cite = claim["cite"]
    if claim["category"] == claim_files.CODE:
        return f"[@{claim['source_key']}, {cite['line']}]"
    if claim["category"] != claim_files.WRITTEN:
        return f"[@{claim['source_key']}, {stamp(cite['start'])}]"
    line = cite.get("line")
    return f"[@{claim['source_key']}, {line}]" if line else f"[@{claim['source_key']}]"


def attach_keys(claims: list[dict], keys: dict[str, str]) -> None:
    for claim in claims:
        claim["source_key"] = keys[media.source_id(claim)]
        claim["cite_text"] = citation_of(claim)


def format_claims(section: sections.Section, claims: list[dict]) -> str:
    """The user message for one section: its scope and its claims, newest first within a subject."""
    ordered = sorted(claims, key=lambda c: (c["cite"].get("date") or "", c["id"]), reverse=True)
    ordered.sort(key=lambda c: c["subject"].lower())
    out = [f"Section: {section.title}", f"Scope: {section.scope}", "", f"Claims ({len(claims)}):", ""]
    for c in ordered:
        out.append(f"id: {c['id']}")
        out.append(f"confidence: {c['confidence']}")
        out.append(f"date: {c['cite'].get('date') or 'undated'}")
        out.append(f"subject: {c['subject']}")
        out.append(f"claim: {c['claim']}")
        if c.get("code"):
            out.append("code:")
            out += [f"    {line}" for line in c["code"].splitlines()]
        out += [f"cite: {c['cite_text']}", ""]
    return "\n".join(out)


def shrank(result: check.Result, floor: int) -> list[str]:
    """The problem to report when a page states fewer rules than `floor`, else nothing."""
    if result.rules >= floor:
        return []
    return [f"the page states {result.rules} rules; the section had {floor} or more before, so every rule that the "
            "claims support must stay"]


def code_dropped(dropped: dict[str, str], claims: list[dict]) -> list[str]:
    """Problems for code claims dropped as `duplicate` or `weak`: public code and a video or post that state one rule
    are two sources of it, so the paragraph cites both."""
    code = {c["id"]: c for c in claims if c["category"] == claim_files.CODE}
    return [f"claim {cid} is code and is never a `{why}`: add {code[cid]['cite_text']} to the citation group of the "
            "paragraph that states the same rule"
            for cid, why in sorted(dropped.items()) if cid in code and why in ("duplicate", "weak")]


def ask(section: sections.Section, claims: list[dict], call: Callable[[str, str], str], system: str,
        attempts: int, floor: int = 0) -> Outcome:
    """Write one section, asking again with the problems listed until the checks pass or `attempts` run out. A page
    with fewer than `floor` rules is a problem too, so a rewrite never drops what the section said before."""
    prompt = format_claims(section, claims)
    outcome = Outcome()
    user = prompt
    for attempt in range(1, attempts + 1):
        outcome.attempts = attempt
        body, dropped = check.split_output(call(system, user))
        outcome.body, outcome.dropped = body, dropped
        if not body.strip() and dropped:
            outcome.result, outcome.problems = check.Result(), []
            return outcome
        outcome.result = check.check_page(body, claims)
        outcome.problems = outcome.result.problems + shrank(outcome.result, floor) + code_dropped(dropped, claims)
        if not outcome.problems:
            return outcome
        listing = "\n".join(f"- {p}" for p in outcome.problems[:30])
        user = (f"{prompt}\n\nYour previous answer had these problems:\n{listing}\n\nYour previous answer:\n{body}\n\n"
                "Write the whole section again, fixing every problem and keeping everything else that was fine. "
                "Same output format.")
    return outcome


MERGE_KEEP = 0.75  # of the draft's rules and of the claims it cites
SHRINK_KEEP = 0.8  # of the rules a section had before it is written again


def merge(claims: list[dict], body: str, call: Callable[[str, str], str], system: str, attempts: int) -> Outcome:
    """Second step: combine sentences that state one rule, drop trivia and order the rules. The answer goes through
    the same checks as a first draft, and must keep at least `MERGE_KEEP` of the rules. `problems` is not empty when
    every attempt failed; the draft is then kept."""
    outcome = Outcome(body=body)
    before = check.check_page(body, claims)
    original = before.rules
    user = body
    for attempt in range(1, attempts + 1):
        outcome.attempts = attempt
        merged, _ = check.split_output(call(system, user))
        outcome.result = check.check_page(merged, claims)
        outcome.problems = list(outcome.result.problems)
        if not outcome.problems and outcome.result.rules < original * MERGE_KEEP:
            outcome.problems = [f"too much was removed: {outcome.result.rules} rules left of {original}"]
        elif not outcome.problems and len(outcome.result.cited_claims) < len(before.cited_claims) * MERGE_KEEP:
            outcome.problems = [f"too many sources were dropped: {len(outcome.result.cited_claims)} cited left of "
                                f"{len(before.cited_claims)}"]
        if not outcome.problems:
            outcome.body = merged
            return outcome
        listing = "\n".join(f"- {p}" for p in outcome.problems[:30])
        user = (f"{body}\n\nYour previous answer had these problems:\n{listing}\n\nYour previous answer:\n{merged}\n\n"
                "Write the whole page again, fixing every problem. Same output format.")
    return outcome


def body_of(text: str) -> str:
    """The body of a written page in the model's form: what follows the title and the scope line, with its numbered
    references written out as `[@key, place]`."""
    text = to_inline(text)
    return text.split("\n\n", 2)[2] if text.count("\n\n") >= 2 else text


def page(section: sections.Section, body: str) -> str:
    """The stored page: title, scope line and the body with its citations numbered."""
    return to_numbered(f"# {section.title}\n\n{section.scope}\n\n{body.strip()}\n")


def folders(index: Path = INDEX_PATH) -> dict[str, str]:
    """The folder of each page, by the groups of `index.toml`."""
    return page_folders(index)


def load_state(path: Path) -> dict:
    return json.loads(path.read_text(encoding="utf-8")) if path.exists() else {"sections": {}, "left_out": {}}


def save_state(path: Path, state: dict) -> None:
    path.write_text(json.dumps(state, indent=1, sort_keys=True, ensure_ascii=False) + "\n", encoding="utf-8")


def summarize(claims: list[dict], outcome: Outcome) -> dict:
    """The state entry of a written section: how its claims were used."""
    ids = {c["id"] for c in claims}
    used = outcome.result.cited_claims & ids if outcome.result else set()
    reasons: dict[str, int] = {}
    for cid, why in outcome.dropped.items():
        if cid in ids and cid not in used:
            reasons[why] = reasons.get(why, 0) + 1
    return {
        "claims": len(claims),
        "used": len(used),
        "dropped": dict(sorted(reasons.items())),
        "rules": outcome.result.rules if outcome.result else 0,
        "citations": outcome.result.citations if outcome.result else 0,
    }


def run(claims: list[dict], keys: dict[str, str], smap: list[sections.Section], call: Callable[[str, str], str] | None,
        state: dict, out: Path, only: set[str] | None = None, force: bool = False, workers: int = 2,
        attempts: int = 3, log=lambda message: None, save: Callable[[dict], None] = lambda state: None,
        where: dict[str, str] | None = None) -> dict:
    """Assign and write what changed under `out`, in the folder `where` gives each section (default: the groups of
    `index.toml`); returns the new state. `call=None` writes nothing. `save` gets the state after every section, so
    an interrupted run keeps what it finished. A section that no group lists is an error."""
    where = folders() if where is None else where
    attach_keys(claims, keys)
    by_section, left_out = sections.assign(claims, smap)
    state = {"sections": dict(state.get("sections", {})), "left_out": {k: len(v) for k, v in sorted(left_out.items())}}
    todo = [sid for sid, rows in by_section.items() if rows] if force else sections.changed_sections(by_section, state["sections"])
    if only:
        todo = [sid for sid in todo if sid in only]
    by_id = {s.id: s for s in smap}
    for sid in todo:
        if len(by_section[sid]) > MAX_CLAIMS:
            raise SystemExit(f"section {sid} has {len(by_section[sid])} claims (limit {MAX_CLAIMS}): split it in sections.toml")
    merge_system = MERGE_PROMPT_PATH.read_text(encoding="utf-8")
    merge_id = hashlib.sha256(merge_system.encode()).hexdigest()[:16]
    todo_set = set(todo)
    merge_only = [sid for sid, rows in by_section.items()
                  if rows and sid not in todo_set and (not only or sid in only) and sid in where and (out / where[sid] / f"{sid}.md").exists()
                  and state["sections"].get(sid, {}).get("hash") == sections.section_hash(rows)
                  and state["sections"][sid].get("merge") != merge_id]
    log(f"{len(todo)} of {len(smap)} sections to write: {', '.join(todo) or 'none'}")
    log(f"{len(merge_only)} sections to merge: {', '.join(merge_only) or 'none'}")

    def job(sid: str) -> tuple[Outcome, Outcome | None]:
        """(first draft or the page on disk, merge result); the draft is None-merged when the draft failed."""
        if sid in todo_set:
            floor = int(state["sections"].get(sid, {}).get("rules", 0) * SHRINK_KEEP)
            draft = ask(by_id[sid], by_section[sid], call, PROMPT_PATH.read_text(encoding="utf-8"), attempts, floor)
            if draft.problems:
                return draft, None
        else:
            draft = Outcome(body=body_of((out / where[sid] / f"{sid}.md").read_text(encoding="utf-8")))
            draft.result = check.check_page(draft.body, by_section[sid])
            draft.dropped = {}
        if not draft.result or not draft.result.rules:
            return draft, Outcome(body=draft.body, dropped=draft.dropped, result=draft.result)
        merged = merge(by_section[sid], draft.body, call, merge_system, attempts)
        merged.dropped = draft.dropped
        return draft, merged

    if call is not None and (todo or merge_only):
        out.mkdir(parents=True, exist_ok=True)
        with ThreadPoolExecutor(max_workers=max(1, min(workers, model.MAX_CONCURRENT))) as pool:
            futures = {sid: pool.submit(job, sid) for sid in [*todo, *merge_only]}
            for sid, future in futures.items():
                draft, merged = future.result()
                previous = state["sections"].get(sid, {})
                if merged is None:
                    state["sections"][sid] = {**previous, "failed": draft.problems[:8]}
                    log(f"{sid}: rejected after {draft.attempts} attempts: {draft.problems[0]}")
                    save(state)
                    continue
                final = merged if not merged.problems else draft
                entry = {"hash": sections.section_hash(by_section[sid]), **summarize(by_section[sid], final),
                         "rules_draft": draft.result.rules if draft.result else 0}
                if sid not in todo_set:
                    entry["dropped"] = previous.get("dropped", {})
                if merged.problems:
                    entry["merge_failed"] = merged.problems[:4]
                else:
                    entry["merge"] = merge_id
                state["sections"][sid] = entry
                if entry["rules"] and sid not in where:
                    raise SystemExit(f"section {sid} wrote a page, but no group of tools/spec/index.toml lists it: add it to one")
                target = out / where.get(sid, "") / f"{sid}.md"
                if entry["rules"]:
                    target.parent.mkdir(parents=True, exist_ok=True)
                    target.write_text(page(by_id[sid], final.body), encoding="utf-8")
                elif target.exists():
                    target.unlink()
                save(state)
                note = f" (merge failed: {merged.problems[0]})" if merged.problems else ""
                log(f"{sid}: {entry['rules_draft']} -> {entry['rules']} rules, {entry['citations']} citations, "
                    f"{entry['used']} of {entry['claims']} claims used{note}")
    return state


def totals(state: dict) -> dict:
    entries = state["sections"].values()
    dropped: dict[str, int] = {}
    for entry in entries:
        for why, n in entry.get("dropped", {}).items():
            dropped[why] = dropped.get(why, 0) + n
    return {
        "sections": sum(1 for e in entries if e.get("rules")),
        "rules": sum(e.get("rules", 0) for e in entries),
        "citations": sum(e.get("citations", 0) for e in entries),
        "claims": sum(e.get("claims", 0) for e in entries),
        "used": sum(e.get("used", 0) for e in entries),
        "dropped": dict(sorted(dropped.items())),
        "left_out": state["left_out"],
        "failed": sorted(sid for sid, e in state["sections"].items() if e.get("failed")),
    }


def main() -> int:
    default_sources = os.environ.get("JACKET_SOURCES")
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--sources", type=Path, default=Path(default_sources) if default_sources else None)
    ap.add_argument("--claims", type=Path)
    ap.add_argument("--only", help="comma-separated section ids")
    ap.add_argument("--force", action="store_true", help="write every section, changed or not")
    ap.add_argument("--dry-run", action="store_true")
    ap.add_argument("--workers", type=int, default=model.MAX_CONCURRENT)
    ap.add_argument("--attempts", type=int, default=3)
    ap.add_argument("--out", type=Path, default=OUT)
    ap.add_argument("--state", type=Path, default=STATE_PATH)
    args = ap.parse_args()
    if args.sources is None:
        ap.error("--sources or JACKET_SOURCES is required")
    claims_dir = args.claims or args.sources / "claims"
    claims = claim_files.load_claims(claims_dir, claim_files.load_dates(args.sources))
    catalogue_dir = ROOT / "docs/sources"
    keys_path = catalogue_dir / "media-keys.json"
    _, keys = media.plan_catalogue(claims, args.sources, json.loads(keys_path.read_text(encoding="utf-8")) if keys_path.exists() else {})
    keys = {**keys, **json.loads((catalogue_dir / "keys.json").read_text(encoding="utf-8"))}
    call = None if args.dry_run else model.haiku()
    state = run(claims, keys, sections.load_map(), call, load_state(args.state), args.out,
                only=set(args.only.split(",")) if args.only else None, force=args.force, workers=args.workers,
                attempts=args.attempts, log=lambda m: print(m, file=sys.stderr, flush=True),
                save=lambda s: save_state(args.state, s) if call is not None else None)
    if call is not None:
        save_state(args.state, state)
    if call is not None:
        media.catalogue_cited(claims, args.sources, catalogue_dir, ROOT / "docs/spec")
        print(f"model usage: {json.dumps(call.usage)}", file=sys.stderr)
    print(json.dumps(totals(state), indent=1, sort_keys=True))
    return 1 if totals(state)["failed"] else 0


if __name__ == "__main__":
    sys.exit(main())
