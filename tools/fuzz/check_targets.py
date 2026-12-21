#!/usr/bin/env python3
"""Checks the fuzz manifests: fuzz/stdlib/targets.json (every skip and deny has a reason and names
something that exists) and fuzz/coverage.json (every crate is fuzzed or exempt with a reason, every
target belongs to an area).

    python3 tools/fuzz/check_targets.py

Every module under stdlib/ is fuzzed unless an entry skips it, so the file only holds opt-outs and
tweaks. An entry is named for a module (`Extensions/Json`) or a glob over module names (`internal/*`).
"""
import fnmatch
import json
import sys

from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
import stdlib_fuzz as sf
from toolkit.repo import ROOT


def problems(config: dict, modules: list[str]) -> list[str]:
    found = []
    for key, settings in config.items():
        matched = [m for m in modules if fnmatch.fnmatchcase(m, key)]
        if not matched:
            found.append(f'{key}: names no module under stdlib/')
            continue
        if 'allow' in settings:
            found.append(f'{key}: `allow` is gone; list what to leave out under `deny`, with reasons')
        if 'skip' in settings and not str(settings['skip']).strip():
            found.append(f'{key}: skip needs a reason')
        deny = settings.get('deny', {})
        if not isinstance(deny, dict):
            found.append(f'{key}: deny maps each procedure to its reason')
            deny = {}
        hooks = settings.get('hooks')
        if hooks and not (ROOT / 'fuzz/stdlib' / hooks).is_file():
            found.append(f'{key}: hooks file {hooks} does not exist')
        if any(c in key for c in '*?[') and (deny or hooks):
            found.append(f'{key}: a glob entry may only skip modules')
            continue
        if 'skip' in settings:
            continue
        names = set(sf.module_names(key))
        for proc, reason in deny.items():
            if not str(reason).strip():
                found.append(f'{key}.{proc}: deny needs a reason')
            if proc not in names:
                found.append(f'{key}.{proc}: names no declaration of the module')
        for field in ('pointers', 'nullable'):
            for proc in settings.get(field, []):
                if proc not in names:
                    found.append(f'{key}.{proc}: names no declaration of the module ({field})')
        for proc in settings.get('arity', {}):
            if proc not in names:
                found.append(f'{key}.{proc}: names no declaration of the module (arity)')
    return found


def coverage_problems(manifest: dict, compiler: dict, crates: list[str]) -> list[str]:
    """What is wrong with fuzz/coverage.json: a crate with no entry, a missing reason, a target no area lists."""
    known = {*compiler, *manifest['sessions']}
    areas = manifest['areas']
    found = [f'crate {c}: has no entry in fuzz/coverage.json' for c in crates if c not in areas]
    listed = set()
    for area, entry in areas.items():
        if 'exempt' in entry and not str(entry['exempt']).strip():
            found.append(f'{area}: exempt needs a reason')
        for target in entry.get('targets', []):
            listed.add(target)
            if target not in known:
                found.append(f'{area}: names the unknown target {target}')
        if 'stdlib' in entry:
            listed.add('stdlib')
        if not ({'exempt', 'targets', 'stdlib'} & entry.keys()):
            found.append(f'{area}: needs `targets`, `stdlib` or `exempt`')
    found += [f'{t}: no area of fuzz/coverage.json lists it' for t in sorted(known - listed)]
    return found


def workspace_crates() -> list[str]:
    return sorted(p.parent.name for p in (ROOT / 'crates').glob('*/Cargo.toml'))


def main() -> int:
    config = sf.load_config()
    found = problems(config, sf.discover_modules())
    manifest = json.loads((ROOT / 'fuzz/coverage.json').read_text(encoding='utf-8'))
    found += coverage_problems(manifest, json.loads((ROOT / 'fuzz/targets.json').read_text(encoding='utf-8')), workspace_crates())
    for line in found:
        print(line, file=sys.stderr)
    skipped = [m for m in sf.discover_modules() if sf.skip_reason(config, m)]
    print(f'{len(sf.discover_modules()) - len(skipped)} modules fuzzed, {len(skipped)} skipped, {len(found)} problem(s)')
    return 1 if found else 0


if __name__ == '__main__':
    sys.exit(main())
