#!/usr/bin/env python3
"""Clippy for the crates a push changes, and the stdlib tests its stdlib changes can affect.

`check` runs CI's lint (`cargo clippy --all-targets --locked -- -D warnings`) on the workspace
packages whose files differ between HEAD and the default branch (`jaic` for Windows and macOS too), and `jacket test` on the stdlib
modules whose sources changed (the stdlib runtime tests are not part of
`cargo nextest`, so CI would be the first to run them), and `cargo check` on the `fuzz/` workspace
when a crate it builds changed (no build of the main workspace compiles it), then records that
HEAD's tree passed.
Only those modules' own tests run: finding every test a change can reach (`--changed`) compiles
every root with the debug compiler, minutes where the modules take seconds, and CI runs the rest. Run it before pushing: a cold build takes minutes, and git holds the SSH connection to the
remote while its pre-push hook runs, so a slow lint there gets the connection closed.

With no argument it is the clippy part of the pre-push hook (tools/dev/pre_push.py), with git's ref lines
on stdin. It never runs cargo: it fails when a pushed commit changes Rust and its tree has no record
of a passing `check` covering those packages.
"""

import importlib.util
import json
import os
import platform
import re
import shutil
import subprocess
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
import build_slot  # noqa: E402
import dev  # noqa: E402
from repo_output import output_dir  # noqa: E402
from toolkit import devenv, rust  # noqa: E402
from toolkit.hashing import sha256_file  # noqa: E402
from toolkit.repo import ROOT, cargo_binary, cargo_target_dir  # noqa: E402
import tomllib  # noqa: E402

RUSTUP = "https://rustup.rs"
ZERO = "0" * 40
# Code gated to x86-64 is not compiled, so not linted, on an arm64 Mac.
X86_TARGET = "x86_64-apple-darwin"
# The other systems whose `jaic` code `check` lints too: the host's lint compiles none of it. The crate
# needs no C toolchain for them; the ones that link LLVM do, and CI builds those.
OTHER_SYSTEMS = {"Windows": "x86_64-pc-windows-msvc", "Darwin": "aarch64-apple-darwin"}
# The stamp's name for "the stdlib tests the change can affect passed", beside the package names.
STDLIB_TESTS = "stdlib-tests"
# The stamp's name for "the `fuzz/` workspace still compiles".
FUZZ_CHECK = "fuzz-check"
# The stdlib files whose module's tests `check` runs: sources, which hold the golden outputs.
STDLIB_SUFFIXES = (".jai",)
KEPT_STAMPS = 20
X86_ONLY_TEST = re.compile(r'#!?\[cfg\(target_arch = "x86_64"\)\]')


def git(*args: str) -> str:
    return subprocess.run(["git", *args], cwd=ROOT, capture_output=True, text=True, encoding="utf-8").stdout


def default_base(commit: str) -> str:
    """The commit of the default branch `commit` was made from. Fails when this clone lacks it:
    without it nothing would look changed, and every check would pass."""
    base = git("merge-base", commit, "origin/main").strip()
    if base:
        return base
    fetch = "git fetch origin main:refs/remotes/origin/main"
    if git("rev-parse", "--is-shallow-repository").strip() == "true":
        fetch = "git fetch --unshallow origin main:refs/remotes/origin/main"
    sys.exit(f"pre-push: this clone has no `origin/main` to compare {commit[:10]} with; run `{fetch}`")


def changed_files(lines: list[str]) -> set[str]:
    files: set[str] = set()
    for line in lines:
        parts = line.split()
        if len(parts) != 4 or parts[1] == ZERO:
            continue  # a deleted ref pushes nothing
        # What the pushed commit changes against the default branch, as `check` lints it: the
        # remote tip of a rebased branch is an old base and would also count main's changes.
        local = parts[1]
        # Both ends of a rename, and names as they are: a space or a non-ASCII letter is part of one.
        files.update(git("-c", "core.quotepath=off", "diff", "--name-only", "--no-renames",
                         f"{default_base(local)}...{local}").splitlines())
    return files


def stamp_file() -> Path:
    path = Path(git("rev-parse", "--git-path", "jacket-clippy-ok").strip())
    return path if path.is_absolute() else ROOT / path


def read_stamps(path: Path) -> dict[str, set[str]]:
    """Trees that passed clippy, each with the packages linted: lines of `<tree> <package>...`."""
    stamps: dict[str, set[str]] = {}
    try:
        lines = path.read_text(encoding="utf-8").splitlines()
    except OSError:
        return stamps
    for line in lines:
        tree, *names = line.split()
        stamps[tree] = set(names)
    return stamps


def write_stamp(path: Path, tree: str, selected: list[str]) -> None:
    """Records `tree` as linted, keeping the most recent trees only."""
    stamps = read_stamps(path)
    stamps.pop(tree, None)
    stamps[tree] = set(selected)
    recent = list(stamps.items())[-KEPT_STAMPS:]
    path.write_text("".join(f"{t} {' '.join(sorted(n))}\n" for t, n in recent), encoding="utf-8")


def tree_of(commit: str) -> str:
    return git("rev-parse", f"{commit}^{{tree}}").strip()


def stdlib_files(files: set[str]) -> list[str]:
    """The changed stdlib sources, whose tests `check` runs."""
    return sorted(f for f in files if f.startswith("stdlib/") and f.endswith(STDLIB_SUFFIXES))


def stdlib_roots(files: list[str]) -> list[str]:
    """The test roots of the modules holding `files`: the nearest folder above each, outside its
    `tests/`, that has a `tests/` folder."""
    roots = set()
    for file in files:
        parts = Path(file).parts
        if "tests" in parts:
            parts = parts[: parts.index("tests")]
        for end in range(len(parts), 1, -1):
            if (ROOT.joinpath(*parts[:end]) / "tests").is_dir():
                roots.add(Path(*parts[:end]).as_posix())
                break
    return sorted(roots)


def fuzz_crates() -> set[str]:
    """The packages of this repository the `fuzz/` workspace builds: those its lock file has no source
    for."""
    lock = tomllib.loads((ROOT / "fuzz/Cargo.lock").read_text(encoding="utf-8"))
    return {p["name"] for p in lock["package"] if "source" not in p}


def needs_fuzz_check(files: set[str], selected: list[str]) -> bool:
    """Whether `files`, which belong to the packages `selected`, can stop `fuzz/` compiling."""
    own = any(f.startswith("fuzz/") and f.endswith((".rs", "Cargo.toml", "Cargo.lock")) for f in files)
    return own or not fuzz_crates().isdisjoint(selected)


def required(files: set[str]) -> list[str]:
    """What a passing `check` must have covered for `files`: the packages to lint, FUZZ_CHECK and
    STDLIB_TESTS."""
    selected = packages(files)
    return (selected + ([FUZZ_CHECK] if needs_fuzz_check(files, selected) else [])
            + ([STDLIB_TESTS] if stdlib_files(files) else []))


def unlinted(lines: list[str], stamps: dict[str, set[str]]) -> list[tuple[str, list[str]]]:
    """The pushed refs whose changes have no passing `check`, as (local commit, what it must cover)."""
    missing = []
    for line in lines:
        selected = required(changed_files([line]))
        if selected and not set(selected) <= stamps.get(tree_of(line.split()[1]), set()):
            missing.append((line.split()[1], selected))
    return missing


# Files that change how every package builds or lints.
WORKSPACE_FILES = {"Cargo.toml", "Cargo.lock", "rust-toolchain.toml", ".cargo/config.toml", "clippy.toml", "rustfmt.toml"}


def packages(files: set[str]) -> list[str]:
    """The workspace packages owning the changed Rust or `Cargo.toml` files, or all of them for a
    workspace-wide file such as `rust-toolchain.toml`; exits when cargo cannot say."""
    whole = bool(files & WORKSPACE_FILES)
    if not whole and not any(file.endswith((".rs", "Cargo.toml")) for file in files):
        return []
    if shutil.which("cargo") is None:
        raise SystemExit(
            f"pre-push: cargo not found: install Rust ({RUSTUP}), or skip with JAI_HOOK_SKIP=clippy or git push --no-verify, or set JACKET_HOOKS_NO_CARGO=1 in a job with only a prebuilt toolchain"
        )
    metadata = subprocess.run(
        ["cargo", "metadata", "--no-deps", "--format-version", "1", "--offline"],
        cwd=ROOT,
        capture_output=True,
        text=True, encoding="utf-8",
    )
    if metadata.returncode != 0:
        raise SystemExit(
            f"pre-push: cargo metadata failed; skip with JAI_HOOK_SKIP=clippy or git push --no-verify\n{metadata.stderr}"
        )
    dirs = {
        Path(p["manifest_path"]).parent.relative_to(ROOT).as_posix(): p["name"]
        for p in json.loads(metadata.stdout)["packages"]
        if Path(p["manifest_path"]).is_relative_to(ROOT)
    }
    if whole:
        return sorted(dirs.values())
    found = set()
    for file in files:
        if not (file.endswith(".rs") or file.endswith("Cargo.toml")):
            continue
        # The deepest package directory holding the file.
        owner = max((d for d in dirs if d != "." and file.startswith(d + "/")), key=len, default=None)
        if owner:
            found.add(dirs[owner])
    return sorted(found)


def x86_only_tests(package: str) -> list[str]:
    """The test targets of `package` holding x86-64-gated code (whole-file or per item).

    A file that is its own `[[test]]` in `Cargo.toml` is that target; every other file is a
    module of the `integration` target (`tests/main.rs`), and so is a file in a folder, unless the
    folder holds a target's modules (`native/` for `native.rs`).
    """
    crate = ROOT / "crates" / package
    own = dict(re.findall(r'\[\[test\]\]\nname = "([^"]+)"\npath = "tests/([^"]+)"', (crate / "Cargo.toml").read_text(encoding="utf-8")))
    # A target's file and the folder of the same name, which holds its modules.
    owner = {}
    for name, path in own.items():
        owner[path] = name
        owner[path.removesuffix(".rs").removesuffix("/main")] = name
    targets = set()
    for f in (crate / "tests").rglob("*.rs"):
        if X86_ONLY_TEST.search(f.read_text(encoding="utf-8")):
            relative = f.relative_to(crate / "tests").as_posix()
            targets.add(owner.get(relative) or owner.get(relative.split("/")[0]) or "integration")
    return sorted(targets)


def lint_x86_tests(selected: list[str]) -> int:
    """Clippy the x86-64-only tests on an arm64 Mac, where the host lint never compiles them."""
    if platform.system() != "Darwin" or platform.machine() != "arm64" or "jaic" not in selected:
        return 0
    tests = x86_only_tests("jaic")
    if not tests:
        return 0
    installed = subprocess.run(["rustup", "target", "list", "--installed"], capture_output=True, text=True, encoding="utf-8")
    if X86_TARGET not in installed.stdout.split():
        print(f"pre-push: skipping the x86-64 test lint: `rustup target add {X86_TARGET}` enables it", file=sys.stderr)
        return 0
    print(f"pre-push: clippy jaic x86-64 tests ({' '.join(tests)})", file=sys.stderr)
    command = ["cargo", "clippy", "--locked", "--message-format", "short", "-p", "jaic", "--target", X86_TARGET]
    command += [arg for name in tests for arg in ("--test", name)]
    result = subprocess.run([*command, "--", "-D", "warnings"], cwd=ROOT)
    if result.returncode:
        print("pre-push: x86-64 clippy failed; fix it or push with --no-verify", file=sys.stderr)
    return result.returncode


def lint_other_systems(selected: list[str]) -> int:
    """Clippy `jaic` and its tests for the systems this host is not; fails when a Rust target is missing."""
    targets = [target for system, target in OTHER_SYSTEMS.items() if system != platform.system()]
    if "jaic" not in selected:
        return 0
    installed = subprocess.run(["rustup", "target", "list", "--installed"], capture_output=True, text=True, encoding="utf-8")
    missing = [target for target in targets if target not in installed.stdout.split()]
    if missing:
        print(f"pre-push: linting jaic for other systems needs their Rust targets: rustup target add {' '.join(missing)}", file=sys.stderr)
        return 1
    print(f"pre-push: clippy jaic for {' '.join(targets)}", file=sys.stderr)
    command = ["cargo", "clippy", "--all-targets", "--locked", "--message-format", "short", "-p", "jaic"]
    command += [arg for target in targets for arg in ("--target", target)]
    result = subprocess.run([*command, "--", "-D", "warnings"], cwd=ROOT)
    if result.returncode:
        print("pre-push: jaic fails clippy for another system", file=sys.stderr)
    return result.returncode


def fuzz_check() -> int:
    """`cargo check` of the `fuzz/` workspace, which has its own lock file."""
    print("pre-push: cargo check fuzz/", file=sys.stderr)
    result = subprocess.run(["cargo", "check", "--all-targets", "--locked", "--message-format", "short",
                             "--manifest-path", str(ROOT / "fuzz/Cargo.toml")], cwd=ROOT)
    if result.returncode:
        print("pre-push: fuzz/ does not compile; fix it or push with --no-verify", file=sys.stderr)
    return result.returncode


def format_check(files: set[str]) -> int:
    """`cargo fmt --check` and `rust-spacing --check` when `files` hold Rust or the rustfmt config."""
    if not any(f.endswith(".rs") or f == "rustfmt.toml" for f in files):
        return 0
    print("pre-push: cargo fmt and rust-spacing --check", file=sys.stderr)
    for command in (
        rust.cargo_fmt_command("--all", "--", "--check"),
        ["cargo", "run", "--quiet", "--locked", "-p", "rust-spacing", "--", "--check"],
    ):
        result = subprocess.run(command, cwd=ROOT)
        if result.returncode:
            print("pre-push: formatting failed; run `python3 tools/dev/dev.py fmt --lang rust`, "
                  "or push with --no-verify", file=sys.stderr)
            return result.returncode
    return 0


def lock_check(files: set[str]) -> int:
    """The pre-commit hook's lock file check, when `files` hold a manifest or a lock file."""
    if not any(Path(f).name in ("Cargo.toml", "Cargo.lock") for f in files):
        return 0
    stale = dev.stale_locks()
    for manifest in stale:
        print(f"pre-push: {Path(manifest).with_name('Cargo.lock').as_posix()} is out of date; run "
              f"`{dev.lock_fix(manifest)}` and commit it", file=sys.stderr)
    return 1 if stale else 0


def dirty_rust() -> bool:
    # Every untracked file by name, not its folder; `-z` leaves names unquoted.
    changes = git("status", "--porcelain", "--untracked-files=all", "--no-renames", "-z").split("\0")
    return any(line[3:].endswith((".rs", "Cargo.toml")) or line[3:] in WORKSPACE_FILES for line in changes)


def check() -> int:
    """Lints what HEAD changes against the default branch and records HEAD's tree when it passes."""
    if os.environ.get("JACKET_HOOKS_NO_CARGO"):
        print("pre-push: JACKET_HOOKS_NO_CARGO is set; skipping clippy", file=sys.stderr)
        return 0
    code = repo_checks()
    if code:
        return code
    head = git("rev-parse", "HEAD").strip()
    files = changed_files([f"HEAD {head} HEAD {ZERO}"])
    selected = packages(files)
    stdlib = stdlib_files(files)
    covered = required(files)
    if not covered:
        print("pre-push: no Rust or stdlib changes to check", file=sys.stderr)
        return 0
    dirty = dirty_rust() or bool(git("status", "--porcelain", "--", "stdlib").strip())
    if dirty:
        print("pre-push: warning: the checks also see uncommitted changes, so this run is not recorded", file=sys.stderr)
    with build_slot.slot():
        code = lock_check(files) or format_check(files)
        if code == 0 and selected:
            code = clippy(selected)
        if code == 0 and FUZZ_CHECK in covered:
            code = fuzz_check()
        if code == 0 and stdlib:
            code = stdlib_tests(stdlib)
    if code == 0 and not dirty:
        write_stamp(stamp_file(), tree_of("HEAD"), covered)
    return code


def repo_checks() -> int:
    """The repository text checks the pre-commit hook runs (test sources, changelog, paths, ...), on
    the whole tree, so commits that reached HEAD without that hook (cherry-picks, rebases) are held too."""
    names = [name for name in dev.REPO_CHECKS if name not in dev.BUILT_REPO_CHECKS]
    failures = dev.repo_check_failures(names, skip_missing=True)
    for script, output in failures.items():
        print(f"pre-push: {script} failed:\n{output}", file=sys.stderr)
    return 1 if failures else 0


IMPORT = re.compile(r'#import(?:,\w+)*\s*"([^"]+)"')
WORD = re.compile(r'"([A-Za-z0-9_]+)"')


def binding_probe_names() -> set[str]:
    """The libraries `tools/native_libs/build_ci_native_bindings.py` builds as test probes."""
    from native_libs import build_ci_native_bindings

    return build_ci_native_bindings.provided_names()


def used_names(roots: list[str], names: set[str]) -> set[str]:
    """The `names` the sources of `roots`, or of the stdlib modules they import, hold as strings.

    A library a test links is named in a string (`#library,system "name"`) in the root or in a module it
    imports, which is followed through `#import "<module>"`. The `tests/` folder of an imported module is not
    read: only the tested roots' own tests are run.

        >>> used_names(["stdlib/freetype"], {"no_such_library_name"})
        set()
    """
    stdlib = ROOT / "stdlib"
    wanted = [(ROOT / root, True) for root in roots]
    seen = set()
    found = set()
    for base, tested in wanted:  # grows as imports are found
        if base in seen:
            continue
        seen.add(base)
        for file in [base] if base.is_file() else sorted(base.rglob("*.jai")):
            if not tested and "tests" in file.relative_to(base).parts:
                continue
            text = file.read_text(errors="replace", encoding="utf-8")
            found |= names & set(WORD.findall(text))
            for module in IMPORT.findall(text):
                for candidate in (stdlib / module, (stdlib / module).with_suffix(".jai")):
                    if candidate.exists():
                        wanted.append((candidate, False))
    return found


# Native test-probe libraries the stdlib tests link against: (what they are, where they are built, the script that
# builds them, the files whose contents decide when they are stale, and, when a build can be limited, the function
# from the tested roots to the `--library` names they link, none meaning the build is skipped).
# `jacket test` also reads them through JAIC_NATIVE_LIBS.
#
# The binding probes build from the pinned source archives of the bindings (SDL, LZ4, ...), which are
# downloaded, so only the probes the roots link are built, with the archives they are built from.
NATIVE_PROBES = (
    ("binding probes", "production-bindings/native", "tools/native_libs/build_ci_native_bindings.py", ("--output", "{out}"),
     ("tools/binding_providers", "tools/native_libs/build_ci_native_bindings.py", "stdlib/Bindings_Generator/tests/driven/sdk"),
     lambda roots: sorted(used_names(roots, binding_probe_names()))),
    ("window drivers", "window-native", "tools/window_render/window_render_native.py", (),
     ("tools/window_render/window_render_native.py", "tools/window_render/window-render-sdl-database.json"), None),
    ("audio output", "audio-native", "tools/native_libs/audio_build_native.py", (),
     ("tools/native_libs/audio_build_native.py", "tools/native_libs/audio_native_plan.json", "stdlib/internal/audio/native"), None),
)


def tree_digest(paths: tuple[str, ...]) -> str:
    """One digest of the contents of `paths` (files, or folders searched whole)."""
    import hashlib

    digest = hashlib.sha256()
    for path in paths:
        base = ROOT / path
        for file in sorted([base] if base.is_file() else base.rglob("*")):
            if file.is_file():
                digest.update(f"{file.relative_to(ROOT).as_posix()}:{sha256_file(file)}\n".encode())
    return digest.hexdigest()


def native_probe_dirs(roots: list[str]) -> list[Path] | None:
    """Builds the native probe libraries the tested `roots` link, when their sources changed since they were last
    built or the probes they need were not (nothing when they are current), and returns the folders that hold them, or None when a build failed.

    A folder that is not marked as built for the current sources (an earlier build that stopped halfway, or one made
    by hand) is deleted first: the binding probe builder only writes into a fresh folder."""
    dirs = []
    for name, folder, script, args, sources, selector in NATIVE_PROBES:
        wanted = selector(roots) if selector else None
        if wanted == []:
            continue
        out = cargo_target_dir(resolve=True) / folder if folder == "audio-native" else output_dir(folder)
        marker = out / ".built-for"
        digest = tree_digest(sources)
        built = set()
        if marker.is_file():
            first, *rest = marker.read_text(encoding="utf-8").splitlines() or [""]
            if first == digest:
                built = set(",".join(rest).split(",")) - {""}
                if wanted is None or set(wanted) <= built:
                    dirs.append(out)
                    continue
        if wanted is not None:
            wanted = sorted(built | set(wanted))  # what an earlier push built stays built
        print(f"pre-push: building the {name}" + (f" ({', '.join(wanted)})" if wanted else ""), file=sys.stderr)
        if any("{out}" in arg for arg in args):
            shutil.rmtree(out, ignore_errors=True)
        command = [sys.executable, str(ROOT / script), *(arg.format(out=out) for arg in args)]
        command += [arg for library in wanted or () for arg in ("--library", library)]
        if subprocess.run(command, cwd=ROOT, env=os.environ).returncode:
            print(f"pre-push: building the {name} failed: {' '.join(command)}", file=sys.stderr)
            return None
        out.mkdir(parents=True, exist_ok=True)
        marker.write_text("\n".join([digest, *([",".join(wanted)] if wanted else [])]) + "\n", encoding="utf-8")
        dirs.append(out)
    return dirs


def native_lib_folders(probes: list[Path]) -> list[Path] | None:
    """The `JAIC_NATIVE_LIBS` folders for the stdlib tests: the probe folders, then any folders the caller set, then the
    checkout's built third-party libraries (`tools/native_libs/build_native_libs.py`). None, after naming the command to
    run, when one of those libraries is not built: the tests would only fail to link."""
    from native_libs import build_native_libs

    absent = build_native_libs.missing()
    if absent:
        print(
            f"pre-push: native libraries not built: {', '.join(absent)}\n"
            f"pre-push: build them with `python3 {ROOT / 'tools/native_libs/build_native_libs.py'} --missing`",
            file=sys.stderr,
        )
        return None
    given = [Path(p) for p in os.environ.get("JAIC_NATIVE_LIBS", "").split(os.pathsep) if p]
    return [*probes, *given, build_native_libs.output_dir()]


def test_font() -> Path | None:
    """The font the text tests draw with: the pinned DejaVu Sans, as in CI, downloaded once. The tests check
    that font's glyphs, so a `JAIC_TEST_FONT_PATH` in the environment is replaced.

    None, after saying why, when it cannot be fetched."""
    try:
        spec = importlib.util.spec_from_file_location("font_fetch", ROOT / "tools/conformance/font/fetch.py")
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        return module.fetch()
    except (OSError, SystemExit) as error:
        print(f"pre-push: the test font is not available ({error}); run `python3 {ROOT / 'tools/conformance/font/fetch.py'}` "
              "with network access", file=sys.stderr)
        return None


def stdlib_tests(files: list[str]) -> int:
    """`jacket test` on the modules holding `files`, natively, with the checkout's debug jaic and jacket.

The native libraries the tests link against (stdlib libraries, binding probes, window drivers, the audio output)
are built first when their sources changed, so a fresh checkout or a stale build never reaches the tests as a
link error."""
    roots = stdlib_roots(files)
    if not roots:
        return 0
    print(f"pre-push: jacket test {' '.join(roots)}", file=sys.stderr)
    build = subprocess.run(["cargo", "build", "--locked", "-q", "-p", "jaic-cli", "-p", "jacket"], cwd=ROOT)
    if build.returncode:
        return build.returncode
    if dev.build_native():
        return 1
    probes = native_probe_dirs(roots)
    if probes is None:
        return 1
    folders = native_lib_folders(probes)
    if folders is None:
        return 1
    font = test_font()
    if font is None:
        return 1
    env = dict(os.environ, JAIC_STDLIB=str(ROOT / "stdlib"), JAIC_NATIVE_LIBS=os.pathsep.join(map(str, folders)),
               JAIC_TEST_FONT_PATH=str(font), PATH=f"{cargo_binary('jaic').parent}{os.pathsep}{os.environ['PATH']}")
    command = [str(cargo_binary("jacket")), "test", "-q", "--needs", "test_font",
               *(arg for root in roots for arg in ("--path", root))]
    result = subprocess.run(command, cwd=ROOT, env=env)
    if result.returncode:
        print("pre-push: stdlib tests failed; fix them or push with --no-verify", file=sys.stderr)
    return result.returncode


def clippy(selected: list[str]) -> int:
    """Clippy for `selected`, as CI runs it."""
    print(f"pre-push: clippy {' '.join(selected)}", file=sys.stderr)
    command = ["cargo", "clippy", "--all-targets", "--locked", "--message-format", "short"]
    command += [arg for name in selected for arg in ("-p", name)]
    result = subprocess.run([*command, "--", "-D", "warnings"], cwd=ROOT)
    if result.returncode:
        print("pre-push: clippy failed; fix it or push with --no-verify", file=sys.stderr)
        return result.returncode
    return lint_other_systems(selected) or lint_x86_tests(selected)


def pushed_diffs(lines: list[str], *paths: str) -> list[str]:
    """The diff each pushed ref makes against the default branch, limited to `paths`, with no context."""
    diffs = []
    for line in lines:
        parts = line.split()
        if len(parts) != 4 or parts[1] == ZERO:
            continue  # a deleted ref pushes nothing
        diffs.append(git("diff", "-U0", f"{default_base(parts[1])}...{parts[1]}", "--", *paths))
    return diffs


ACTION_PIN = re.compile(r"^\+\s*(?:-\s*)?uses:(?!\s*\./)")


def adds_action_pins(diff: str) -> bool:
    """Whether `diff` adds or changes a `uses:` line that names another repository's action.

    An action of this repository (`uses: ./...`) has no pin.

    A workflow edit that leaves every `uses:` line alone needs no pin check: those pins were checked when
    they were written, and CI checks them all on every push.

        >>> adds_action_pins("+++ b/.github/workflows/ci.yml\\n+      - uses: actions/checkout@abc # v4")
        True
        >>> adds_action_pins("+++ b/.github/workflows/ci.yml\\n+      - uses: ./.github/actions/setup")
        False
        >>> adds_action_pins("+++ b/.github/workflows/ci.yml\\n+        run: just test")
        False
    """
    return any(ACTION_PIN.match(line) for line in diff.splitlines())


def touches_actions(lines: list[str]) -> bool:
    """Whether the pushed commits add or change an action pin."""
    return any(adds_action_pins(d) for d in pushed_diffs(lines, ".github/workflows", ".github/actions"))


def hook(read_lines) -> int:
    """The clippy part of the pre-push hook; `read_lines` gives git's ref lines."""
    if os.environ.get("JACKET_HOOKS_NO_CARGO"):
        print("pre-push: JACKET_HOOKS_NO_CARGO is set; skipping clippy", file=sys.stderr)
        return 0
    missing = unlinted(read_lines(), read_stamps(stamp_file()))
    for commit, selected in missing:
        print(
            f"pre-push: `check` has not passed for {commit[:10]} ({' '.join(selected)})."
            " Run `python3 tools/dev/pre_push_clippy.py check`, then push again",
            file=sys.stderr,
        )
    return 1 if missing else 0


def main() -> int:
    if sys.argv[1:] == ["check"]:
        devenv.apply()
        return check()
    return hook(lambda: sys.stdin.read().splitlines())


if __name__ == "__main__":
    sys.exit(main())
