#!/usr/bin/env python3
"""Compiler benchmarks on the GitHub wiki: record a platform's result, render the page, publish both.

    python3 tools/bench/wiki.py record [--release vX.Y.Z | --jaic PATH] [--out FILE] [--repeat N]
    python3 tools/bench/wiki.py render WIKI_DIR            # write WIKI_DIR/Benchmarks.md from WIKI_DIR/benchmarks/*.json
    python3 tools/bench/wiki.py publish RESULT.json        # clone the wiki, store the file, regenerate the page, push

`publish` reads a token from GH_TOKEN or GITHUB_TOKEN. Results are never committed to the repository.

The set of programs is `tools/bench/wiki_set.py` (`record --list` prints it); all but `hello` come from the upstream
corpus, so every compile and run is inside the benchmark sandbox, and `record` refuses `--no-sandbox` for a corpus row.
Compile programs are timed in check, build and optimized modes; a run program is built once and its executable runs
`--repeat` times after `--warmup` runs. A build or run row is recorded once per code generator the `jaic` supports (asked
from `jaic -backend`, and counted for a mode only when a one-line program builds that way); a row built by another
code generator than asked is listed under "Not recorded" with the reason.

`record` times one `jaic` and names it: `--jaic target/release/jaic` times this checkout at its commit (a release
build; it refuses uncommitted tracked changes), `--release v0.45.0` a published release (default: the latest), whose
archive is checked against `SHA256SUMS`. Record every platform on the page at the same commit or release. `publish`
refuses a file that names neither. A row that failed is recorded as failed and `record` exits 1. The file holds medians,
minima and maxima of wall time, CPU time and peak memory, the median of each `-timings_raw` stage, throughput, program
and executable sizes, and a `host` block (OS, CPU, cores, RAM, disk kind; probes in `wiki_host.py`). Nothing else about
the machine is recorded, and `record` refuses to write a file that still names the home folder, checkout, temp folder,
user or host. Close other programs first and do not build alongside; `--only ray-tracer/build --repeat 1 --warmup 0`
records a subset for a quick check.

`publish` clones the wiki, stores the file as `benchmarks/<platform>.json`, regenerates `Benchmarks.md` from every file
there, commits `Benchmarks: <platform>` and pushes, starting again from a fresh clone up to three times if another
platform pushed first. It needs write access (a token in the environment, sent as an HTTP header, or your git
credentials; `--wiki-url` publishes elsewhere). If the clone says the repository is not found, create the first wiki page in
the web UI. The wiki is also written by `tools/ci/scheduled_report.py` (`Scheduled-checks.md`) and `tools/wiki/sync.py`;
none touches another's pages. `render` writes the page alone: a hardware table with a column per platform, a table of
the programs, and one table per statistic with the best value of each row in bold when more than one platform has one. The same files give the same page.
Exit status: 0 done (or nothing to change), 1 the recording had failed workloads, 2 the wiki could not be updated.
"""
from __future__ import annotations

import argparse
import base64
import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from bench import wiki_page, wiki_record, wiki_release

WIKI_URL = 'https://github.com/matteopolak/jacket.wiki.git'
PUSH_ATTEMPTS = 3
PLATFORM = re.compile(r'^[a-z0-9]+-[a-z0-9]+$')
NO_WIKI = ('the wiki has no pages yet, so GitHub has not created its repository: create the first page '
           'in the web UI (Wiki tab, "Create the first page"), then publish again')


class WikiError(Exception):
    """The wiki could not be read or updated; the message says what to do."""


def git_environment(token: str | None, url: str) -> dict[str, str]:
    """The environment for git: the token as an `Authorization` header for https URLs, set through
    `GIT_CONFIG_*` so it appears on no command line, and a committer when none is configured."""
    env = dict(os.environ)
    env['GIT_TERMINAL_PROMPT'] = '0'
    if token and url.startswith('https://'):
        basic = base64.b64encode(f'x-access-token:{token}'.encode()).decode()
        index = int(env.get('GIT_CONFIG_COUNT') or 0)  # keep any settings already passed this way
        env.update({'GIT_CONFIG_COUNT': str(index + 1), f'GIT_CONFIG_KEY_{index}': 'http.extraheader',
                    f'GIT_CONFIG_VALUE_{index}': f'Authorization: Basic {basic}'})
    return env


def git(wiki: Path | None, args: list[str], env: dict[str, str], token: str | None) -> str:
    """Run git (in `wiki` when given) and return its output; on failure raise `WikiError` with git's message,
    without the token."""
    command = ['git', '-c', 'commit.gpgsign=false', *args]
    if wiki:
        command[1:1] = ['-C', str(wiki)]
    done = subprocess.run(command, capture_output=True, text=True, env=env, stdin=subprocess.DEVNULL, encoding="utf-8")
    if done.returncode != 0:
        message = (done.stderr or done.stdout).strip()
        if token:
            message = message.replace(token, '***')
        raise WikiError(f'git {args[0]} failed: {message}')
    return done.stdout


def committer(wiki: Path, env: dict[str, str], token: str | None) -> None:
    """Commit as the Actions bot when the machine has no git identity of its own."""
    for key, name in (('user.name', 'jacket-benchmarks'), ('user.email', 'benchmarks@users.noreply.github.com')):
        try:
            if git(wiki, ['config', key], env, token).strip():
                continue
        except WikiError:
            pass
        git(wiki, ['config', key, name], env, token)


COMMIT = re.compile(r'^[0-9a-f]{40}$')


def load_result(path: Path) -> dict:
    """The result file, checked: its format, a platform name safe to use as a file name, and no private values."""
    data = json.loads(path.read_text(encoding='utf-8'))
    if not isinstance(data, dict) or data.get('format') != wiki_record.FORMAT:
        raise WikiError(f'{path.name} is not a result in format {wiki_record.FORMAT}; record it again')
    if not PLATFORM.match(str(data.get('platform'))):
        raise WikiError(f"the platform {data.get('platform')!r} is not of the form <os>-<cpu>")
    jaic = data.get('jaic') or {}
    if not (wiki_release.TAG.match(str(jaic.get('release'))) or COMMIT.match(str(jaic.get('commit')))):
        raise WikiError(f'{path.name} was recorded with neither a published release nor a commit; record it again')
    wiki_record.assert_private(data)
    return data


def update(wiki: Path, data: dict) -> None:
    """Store `data` as `benchmarks/<platform>.json` in the checkout and regenerate the page."""
    folder = wiki / wiki_page.FOLDER
    folder.mkdir(exist_ok=True)
    (folder / f"{data['platform']}.json").write_text(json.dumps(data, indent=2) + '\n', encoding='utf-8')
    wiki_page.write(wiki)


def publish(result: Path, url: str = WIKI_URL, token: str | None = None) -> str:
    """Put one platform's result on the wiki. Returns what happened: 'unchanged' or 'pushed'. A push that
    loses a race with another platform's publish starts over from a fresh clone."""
    data = load_result(result)
    env = git_environment(token, url)
    for attempt in range(1, PUSH_ATTEMPTS + 1):
        with tempfile.TemporaryDirectory(prefix='bench-wiki-') as scratch:
            wiki = Path(scratch) / 'wiki'
            try:
                git(None, ['clone', '--quiet', url, str(wiki)], env, token)
            except WikiError as error:
                if re.search(r'not found|404', str(error), re.IGNORECASE):
                    raise WikiError(NO_WIKI) from None
                raise
            update(wiki, data)
            git(wiki, ['add', '--all', wiki_page.FOLDER, wiki_page.PAGE], env, token)
            if not git(wiki, ['status', '--porcelain'], env, token).strip():
                return 'unchanged'
            committer(wiki, env, token)
            git(wiki, ['commit', '--quiet', '-m', f"Benchmarks: {data['platform']}"], env, token)
            try:
                git(wiki, ['push', '--quiet', 'origin', 'HEAD'], env, token)
                return 'pushed'
            except WikiError:
                if attempt == PUSH_ATTEMPTS:
                    raise
    raise AssertionError('unreachable')


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest='command', required=True)
    wiki_record.add_arguments(commands.add_parser('record', help='run the benchmark set and write a result file'))
    render = commands.add_parser('render', help='write Benchmarks.md from the result files of a wiki checkout')
    render.add_argument('dir', type=Path, help='the wiki checkout (has benchmarks/*.json)')
    pub = commands.add_parser('publish', help='store a result on the wiki and regenerate the page')
    pub.add_argument('result', type=Path, help='the file `record` wrote')
    pub.add_argument('--wiki-url', default=WIKI_URL, help='the wiki repository (default: %(default)s)')
    return parser


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    try:
        if args.command == 'record':
            return wiki_record.run(args)
        if args.command == 'render':
            print(wiki_page.write(args.dir))
            return 0
        token = os.environ.get('GH_TOKEN') or os.environ.get('GITHUB_TOKEN')
        print(publish(args.result, args.wiki_url, token))
        return 0
    except (WikiError, OSError, ValueError) as error:
        print(f'error: {error}', file=sys.stderr)
        return 2


if __name__ == '__main__':
    sys.exit(main())
