#!/usr/bin/env python3
"""Check the formatting of the workspace's Rust sources, and that every authored crate is part of the checked workspace.

`rustfmt` lays out lines; `tools/rust-spacing` adds the blank lines it never adds, so guard blocks, `let` runs and items stand apart.

## Running it

```sh
cargo fmt --all
cargo run -p rust-spacing            # every .rs file under crates/ and tools/rust-spacing/
cargo run -p rust-spacing -- --check # list files that would change; exit 1 (CI, hooks)
cargo run -p rust-spacing -- a.rs b/ # given files and directories only
```
`python3 tools/dev/dev.py fmt --lang rust` runs both. The pre-commit hook checks the staged files, and `dev.py fmt --lang rust --check` on the whole workspace runs this script, which is CI's check. `rust-spacing` exits with 2 when a file is not valid Rust.

## Rules

The tool parses each file with `syn` and works from statement and item spans. It only inserts blank lines: code is never changed, an existing blank line stays, and a second run changes nothing. A comment or attribute directly above a statement belongs to it, so the blank line goes above the comment.

Between two statements of a block, a blank line goes in when:

- either is a multi-line `if`, `match`, `loop`, `while` or `for` (a guard block);
- either is a multi-line item (`fn`, `struct`, ...);
- the first is a `let` and the second is not, which ends a run of `let`s. A lone `let` stays attached to the block's last single-line statement (`let n = f(); n + 1`, or `return n;`);
- the second is the last statement of a block of three or more and is a `return`, `break` or `continue`.

Between two items of a file, `mod`, `impl`, `trait` or `extern` block, a blank line goes in when either is multi-line (attributes count) or one is an import (`use`, `extern crate`, `mod name;`) and the other is not. Two imports in a row are left to rustfmt's `group_imports`. Runs of one-line items (constants, aliases, trait method signatures) stay together, with or without doc comments and attributes on a `const`, `static` or `type`.

```rust,ignore
// before
fn load(path: &Path) -> Result<Config> {
    let text = fs::read_to_string(path)?;
    let mut config = parse(&text)?;
    if config.name.is_empty() {
        config.name = default_name(path);
    }
    validate(&config)?;
    log(&config);
    return Ok(config);
}

// after
fn load(path: &Path) -> Result<Config> {
    let text = fs::read_to_string(path)?;
    let mut config = parse(&text)?;

    if config.name.is_empty() {
        config.name = default_name(path);
    }

    validate(&config)?;
    log(&config);

    return Ok(config);
}
```
Statements inside macro invocations are token trees and are left alone, as are statements that share a line with another.

## Changing it

- Rules live in `Pass::block` and `Pass::items` in `tools/rust-spacing/src/lib.rs`; classification of a statement is `node_of_stmt`.
- Add the rule as a case in `tools/rust-spacing/src/tests.rs` first (`check(input, expected)` also asserts the output is a fixed point).
- Gotcha: spans are 1-based lines and 0-based columns, from `proc-macro2`'s `span-locations`. Never insert inside a statement's own span.
- After a rule change, run the tool over the workspace and commit the result on its own (`style(rust): ...`).

## Config file and skipping the hook

`rustfmt.toml` at the root. Flags: `--check`. No environment variables. The hook skips the check with `JAI_HOOK_SKIP=spacing`.

## Crates used

`syn` (parsing, spans) and `proc-macro2` with `span-locations`, both pinned in `tools/rust-spacing/Cargo.toml`.

## rustfmt options

`rustfmt.toml` sets edition and style edition 2024, `max_width = 100`, `newline_style = "Unix"` and `blank_lines_upper_bound = 2`, and uses unstable options, so it runs on the pinned nightly `rustfmt`. These options come on top of the defaults:

| Option | Effect |
| --- | --- |
| `group_imports = "StdExternalCrate"` | `std`, then other crates, then `crate`/`self`/`super`, each group set apart |
| `format_code_in_doc_comments` | Examples in `///` comments are formatted like code |
| `normalize_doc_attributes` | `#[doc = "..."]` becomes `///` |
| `use_field_init_shorthand`, `use_try_shorthand` | `S { a }` for `S { a: a }`, `?` for `try!` |
| `condense_wildcard_suffixes` | `(a, ..)` for `(a, _, _)` |
| `reorder_impl_items` | Associated types and consts before methods in an `impl` |
| `format_macro_matchers` | `macro_rules!` matchers are laid out like code |
| `struct_variant_width = 0` | Enum struct variants always span lines, like struct literals |
| `struct_lit_single_line = false`, `fn_single_line = false`, `empty_item_single_line = false` | Struct literals, function bodies and empty items span lines |
| `single_line_if_else_max_width = 0`, `single_line_let_else_max_width = 0` | `if`/`else` and `let`/`else` never sit on one line |

## Blame

`.git-blame-ignore-revs` lists the workspace-wide formatting commits. Run `git config blame.ignoreRevsFile .git-blame-ignore-revs` once so `git blame` skips them; GitHub reads the file on its own. Add a commit there whenever a formatter change rewrites the whole workspace.
"""
from fnmatch import fnmatch
from pathlib import Path
import subprocess
import sys

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from toolkit import rust
from toolkit.repo import ROOT
import tomllib


STANDALONE_MANIFESTS: tuple[str, ...] = ()


def standalone_manifests(root: Path) -> list[str]:
    return [manifest for manifest in STANDALONE_MANIFESTS if (root / manifest).is_file()]


def uncovered_packages(root: Path) -> list[str]:
    workspace = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]
    covered = {root / manifest for manifest in standalone_manifests(root)}
    for pattern in workspace["members"]:
        for directory in root.glob(pattern):
            relative = directory.relative_to(root).as_posix()
            if not any(fnmatch(relative, excluded) for excluded in workspace.get("exclude", [])):
                covered.add(directory / "Cargo.toml")

    authored = {path for path in (root / "crates").rglob("Cargo.toml")
                if "package" in tomllib.loads(path.read_text(encoding="utf-8"))}
    authored.update(root / manifest for manifest in standalone_manifests(root))
    return sorted(path.relative_to(root).as_posix() for path in authored - covered)


def rust_sources(root: Path) -> list[str]:
    """Every tracked Rust source of the workspace crates. `cargo fmt --all` reaches a file only through a `mod`
    item it can read, so a module a macro declares (`rules! { name, ... }`) is formatted by naming it.

    >>> rust_sources(ROOT)[0].startswith("crates/")
    True
    """
    listing = subprocess.run(["git", "-c", "core.quotepath=off", "ls-files", "--", "crates/**/*.rs"], cwd=root,
                             check=True, capture_output=True, text=True, encoding="utf-8").stdout
    return sorted(listing.splitlines())


def main() -> int:
    root = ROOT
    try:
        uncovered = uncovered_packages(root)
        if uncovered:
            print("Authored Rust packages missing from the declared formatter scope:", file=sys.stderr)
            for path in uncovered:
                print(f"  {path}", file=sys.stderr)
            print("Register them in the main workspace or add an explicit standalone format command.",
                  file=sys.stderr)
            return 1

        commands = [rust.cargo_fmt_command("--all", "--", "--check"),
                    rust.rustfmt_command("--edition", "2024", "--check", *rust_sources(root))]
        commands.extend(rust.cargo_fmt_command("--manifest-path", manifest, "--", "--check")
                        for manifest in standalone_manifests(root))
        # rustfmt does not add blank lines inside blocks or between items; tools/rust-spacing does.
        commands.append(["cargo", "run", "--quiet", "--locked", "-p", "rust-spacing", "--", "--check"])
        results = [subprocess.run(command, cwd=root, check=False).returncode
                   for command in commands]
        return int(any(results))
    except (OSError, ValueError, KeyError) as error:
        print(f"Rust formatting check failed: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
