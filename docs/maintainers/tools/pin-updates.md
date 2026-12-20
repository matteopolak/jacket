# Pin updates

`tools/ci/check_pin_updates.py` compares the tool pins with the latest upstream stable release. The pins that are behind are listed on the wiki's [Scheduled checks](scheduled-checks.md) page. Nothing is changed in the repository.

| Pin | Where | Compared with |
| --- | --- | --- |
| rust | `channel` in `rust-toolchain.toml` | the stable channel manifest (`static.rust-lang.org/dist/channel-rust-stable.toml`) |
| llvm | `llvm` in `.github/pins.json` | releases of `llvm/llvm-project` (`llvmorg-X.Y.Z`) |
| just | `just` in `.github/pins.json` | releases of `casey/just` |
| nextest | `nextest` in `.github/pins.json` | releases of `nextest-rs/nextest` (`cargo-nextest-X.Y.Z`) |

The Rust pin is a stable release, behind when a newer stable release is out; a nightly pin would be compared by date instead. A bump also needs `flake.lock`'s `rust-overlay` to list the release; run `nix flake update rust-overlay`. For a nightly pin the check adds a `rust-overlay` row when that input was locked on or before the nightly's day; it reads only the local lock. The nightly of `rust_nightly` is not checked: it moves only when Miri, the fuzzers or rustfmt need a newer one. Versions are compared as numbers (`0.9.100` is after `0.9.99`). Prereleases and drafts are ignored, and a release counts only once it is 14 days old, as for [action pins](action-pins.md). An LLVM release also counts only once it has every archive the release workflow downloads (the `llvm:` entries of `.github/workflows/release.yml`); LLVM sometimes publishes a platform's archive weeks after the others. A new LLVM major or minor needs more than the pin; see [LLVM setup](llvm-setup.md).

## Run it locally

```
python3 tools/ci/check_pin_updates.py
```

Prints each pin that is behind (`GITHUB_TOKEN` raises GitHub's rate limit). Exit status 3 means an upstream answer could not be read.

## Change it

Add a pin to `RELEASES` in `tools/ci/check_pin_updates.py` (repository, tag prefix, how many releases to read) for a GitHub-released tool. Only the newest few releases of a repository are read (the count is in `RELEASES`). Tests: `tools/ci/test_check_pin_updates.py` (recorded data, no network).
