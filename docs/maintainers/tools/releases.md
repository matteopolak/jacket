# Releases and installers

`.github/workflows/release.yml` builds `jaic`, `jailsp`, `jailint`, `jaifmt` and `jacket` for macOS (arm64, Intel), Linux (x86-64, arm64) and Windows (x86-64, arm64), packages six archives (`jacket-<platform>.tar.gz`, `.zip` on Windows), smoke-tests each, and publishes a GitHub release from a pushed `v*` tag. Release notes are the tag's section of `CHANGELOG.md`. Every install channel installs these archives; versions and checksums come from the release, never from hand-kept files.

## Install channels

The channels and their commands are on the [install page](../../tools/install.md). Notes for changing them:

- **Archive names** are written once in each consumer: `install.sh`, `install.ps1`, `RELEASE_ASSETS` in the extension's `src/toolchain.ts`, the Neovim `install.asset_for`, `PLATFORM_ASSETS` in `tools/dev/render_packages.py`, the formula and Scoop manifest templates and setup-jacket's `resolve.sh`. Renaming means changing all together.
- **install.sh** maps `uname` to an archive, finds the latest version from the `releases/latest` redirect, verifies `SHA256SUMS`, unpacks to `~/.local/share/jai/<version>`, symlinks the tools into `~/.local/bin` and removes older versions it installed. It never overwrites a bin entry that isn't a symlink. `JAI_VERSION`, `JAI_INSTALL_DIR` and `JAI_BIN_DIR` configure it; `JAI_BASE_URL` replaces the download URL in both scripts (`file://` allowed, needs `JAI_VERSION`).
- **install.ps1** works in Windows PowerShell 5.1 and 7 and installs under `%LOCALAPPDATA%\Programs\jai\<version>` with a `current` junction on the user `PATH` (no admin rights).
- **Homebrew.** `tools/dev/render_packages.py --version v0.4.0 --sums SHA256SUMS --out out` fills `packaging/homebrew/jacket.rb.tmpl`, which puts the whole archive in `libexec` (licences in the keg, documents in `doc`), so a new file in the archive needs no change. The `homebrew` job (after `publish`; skipped without `HOMEBREW_TAP_TOKEN`) audits, installs from a throwaway tap, then pushes `Formula/jacket.rb` to `matteopolak/homebrew-tap`. A new placeholder needs a value in `substitutions()`. Never re-upload an archive: that changes its hash and breaks that version's formula.
- **Scoop.** The same command fills `packaging/scoop/jacket.json.tmpl`, which installs the Windows archive under Scoop's `apps\jacket\<version>` and shims the five tools. The `scoop` job (after `publish`, on Windows; skipped without `SCOOP_BUCKET_TOKEN`) installs it with a fresh Scoop and runs the tools, then pushes `bucket/jacket.json` to `matteopolak/scoop-bucket`. The manifest's `checkver` and `autoupdate` let Scoop's own tooling follow releases too. `jacket upgrade` recognizes a Scoop install and points to `scoop update jacket`, as it does for Homebrew.
- **No winget.** Unsigned binaries failed Defender validation on every submission; don't re-add without code signing.
- **CI:** the `install-sh`, `install-ps1`, `homebrew` and `scoop` jobs in `ci.yml` run when the installers or `packaging/` change, against the latest published release (and skip those steps if there is none). They publish nothing.

### Nix

`flake.nix` packages `jaic` (with `jacket`, `jailsp`, `jailint`, the debugger visualizers, the bindings generator `jaibindgen` and the libraries jacket builds at their default versions, `nix/jaic.nix`) and `jaifmt` (`nix/jaifmt.nix`), with `apps`, an overlay and a dev shell.

```sh
nix run github:matteopolak/jacket -- hello.jai -interp
nix develop     # then cargo build -p jaic-cli --locked
```

- The layout matches the archives: real binaries in `libexec/jaic/` beside `stdlib/` and `bindings/`, with `makeWrapper` scripts in `bin/`. `nix/toolchain.nix` builds the Rust tools; `nix/jaic.nix` compiles the generator with them and runs `jacket dep fill`. Rust comes from `rust-toolchain.toml` via `rust-overlay`; LLVM is nixpkgs' `llvmPackages_23`.
- **Updating:** `nix flake update` (the `nix` job fails if `flake.lock` is stale); a new LLVM major changes `llvmPackages_NN` and the prefix name in the nix files; anything `jaic` reads at run time must be in the `fileset` in `nix/toolchain.nix` and copied in `postInstall`.
- Library sources are fixed-output fetches of each recipe's default version and its `[sources]` archives, with the recipe's hashes (`nix/recipe-sources.nix`), so a new version needs no change here. A library its project publishes built (`[build.prebuilt]`) is left out; `jacket dep add` fetches it. A `[[when]]` table that applies to a default version would need reading there.
- Another version or target of a library is built on the user's machine as from a release, with that machine's compilers and [libclang](../../tools/recipes.md#libclang).
- The `libclang` output (`nix/libclang.nix`) is what bindings generation reads. The Linux package must not depend on it (`disallowedRequisites`), as it adds about 1 GiB; macOS has clang in its closure already, so there the wrappers name it. The dev shell's LLVM prefix holds it too.
- Of `native-libs/` the package has only `libgenerator_platform`, which `generate_bindings` loads: the other libraries are built from several pinned sources by scripts that download them, which the Nix build cannot do. Libraries a program links come from the store or the system.
- Programs built by the Nix `jaic` use the store's glibc, so they aren't portable to non-Nix systems.
- On macOS the wrapper sets `JAIC_LINKER` to the store's `cc`: jaic would otherwise run the selected Xcode's `ld`, and the build sandbox has an SDK but no Xcode.

## How a release is built

`release.yml` calls `release-leg.yml` once per platform. A leg is two jobs, so that neither reaches its time limit: `bindings` fills the libraries jacket builds (`build_pgo.py --fill-bindings`, a plain build of `jacket` and `jaic`, the generator, then every recipe) and uploads them as `bindings.tar.gz`; `build` takes that folder for its training and its archive (`--bindings`). Both set up the same toolchain (`.github/actions/release-setup`). The `build` job:

1. Downloads the pinned official LLVM (static libraries). Intel macOS uses conda-forge's `llvmdev` ([LLVM setup](../../maintainers/tools/llvm-setup.md)).
2. Builds `jaic-cli` (`lazy-llvm`), the backend library `jaic-backend` (static LLVM inside), `jailsp` and `jailint` through `tools/dev/build_pgo.py --llvm lazy` and strips symbols.
3. Builds `jaifmt` and `jaibindgen` (the [bindings generator](../../tools/recipes.md#the-generator)) with the packaged `jaic` and packages the tools, the backend library beside `jaic` (`libjaic_backend.dylib`, `.so` or `jaic_backend.dll`; lazy backend), `stdlib/`, `native-libs/<platform>/` (native libraries), `native-libs/wasm-wasm32/` and `wasm-wasm64/` (FreeType and HarfBuzz for WebAssembly), `bindings/<platform>/` (the libraries jacket builds, at their default versions, from `jacket dep fill`, run by `tools/ci/recipe_licences.py --fill` in the leg's `bindings` job, which fails when a compiled file asks for a notice nothing ships, and Metal's declarations for every macOS and iOS target; identical files there are hard links, which `tools/ci/link_identical.py` makes and a tar archive stores once; [library recipes](../../tools/recipes.md#libraries-a-release-ships-built)), `bindings/any/` (the declarations the standard library's wrappers import on every other target, from the repository), `README.md`, `CHANGELOG.md`, `LICENSE`, `LICENSE-EXCEPTION`, `THIRD_PARTY.md` ([third-party material](../../third-party.md), with its links pointing at the repository on the web) and `THIRD_PARTY_RUST.txt` (the license texts of the Rust crates linked into the tools, from `tools/ci/rust_notices.py`), `licenses/` (LLVM, its regular expression code and Zstandard, from `tools/ci/toolchain_notices.py`) and `playground/THIRD_PARTY_RUST.txt` (the browser compiler's crates).
4. Windows only: builds the crash runtime into the packaged `stdlib/`.
5. Smoke-tests the package from outside the checkout (`tools/ci/smoke_packaged_compiler.sh` and `tools/ci/release_smoke.py`), so an archive missing a tool or library fails before anything is published. `release_smoke.py archive --archive <file>` unpacks an archive, checks that it holds no libclang, that Metal's declarations and licence are there for every Apple target and an import of them checks (the publish job fails unless those files are the same in every archive, `tools/ci/check_metal_same.py`), that no program or DLL built here needs the Visual C++ redistributable (`jaifmt` and `jaibindgen` get the static runtime from `tools/toolkit/static_runtime.py`; upstream's `wgpu_native.dll` does need it) and that the macOS backend library's install name is `@rpath/libjaic_backend.dylib`, makes a project with its tools and runs every library recipe's test programs against the shipped builds, with no generator, cache or network (a system library's program also for the other targets the release fills, not i686 or s390x Linux or MinGW); it also checks that each library has its licence files.

Before `publish`, `clean-install.yml` runs the same archive checks on machines without LLVM or `lld`, and installs the archives with Homebrew on macOS and Linux x86-64. To try it on the archives of an earlier run: `gh workflow run clean-install.yml -f run_id=<run> -f version=X.Y.Z`.

The browser compiler `jacket doc` puts in every site is built once, before the platform jobs, by `playground-asset.yml` (`tools/browser/build_scripting_wasm.py`, then `tools/browser/stage_playground.py`) and uploaded as the `playground` artifact. Each platform job downloads it and `tools/ci/package_release.sh` copies it into the archive as `playground/`, beside `stdlib/`. The smoke test builds a site with the packaged `jacket`. `jacket doc` finds the folder beside the real executable ([jacket doc](../../tools/jacket-doc.md#the-browser-compiler)), so an installer must keep it: the Homebrew formula installs it into `libexec`, Scoop and `install.sh` take the whole archive folder, and `jacket upgrade` swaps the whole tree. A Nix build from source has none and `jacket doc` there says so; it needs `--no-playground`. To try the folder before a release, run `gh workflow run playground-asset.yml --ref <branch>`. A dry run of `release.yml` (dispatched with no tag) builds every archive as an artifact, each with `playground/`.

`publish` downloads an allowlist of platform archives, the VSIX and compressed docs bundle. It excludes the Pages `artifact.tar` and `pgo-training-*` diagnostic artifacts, writes `toolchain-manifest.json` and `SHA256SUMS`, and creates the release. It fails when the tag already has a published release, because Homebrew, Scoop and the editor plugins pin its hashes; a draft left by a failed run is completed and published. The store (Marketplace and Open VSX), Neovim mirror, Homebrew, Scoop and Zulip announcement ([community chat](../../tools/community-chat.md)) jobs follow. `release-meta` computes the version, tag, dry-run and publishing gates once, and every job's `if:` reads those outputs (a new publishing rule belongs there).

A packaged binary finds its stdlib through `jaic::default_stdlib_dir`: `JAIC_STDLIB`, else `stdlib/` beside the executable (also behind symlinks). `build_pgo.py` builds with `JACKET_PACKAGED_BUILD=1`, which removes the source-tree location a plain `cargo build` has, so nothing of the build machine is built in (the smoke test runs a lone copy of `jaic` and checks that its error names no checkout path); without either, `jaic`, `jailint` and `jailsp` stop with the missing-stdlib error (prelude selection).

### Bindings

`Bindings_Generator`'s `generate_bindings` needs at run time: the `generator_platform` helper (in `native-libs/<platform>/` on every platform), the machine's own [libclang](../../tools/recipes.md#libclang), and a C compiler plus `llvm-nm` from `PATH`. No archive holds a libclang: the helper finds and loads it, and says how to install one. Failures name the library and every directory searched. A checkout builds developer copies with `tools/native_libs/ci_native_deps.sh developer`.

### PGO and BOLT

The Linux archives are built on the `ubuntu-22.04` and `ubuntu-22.04-arm` runners, so they need glibc 2.35 (Ubuntu 22.04, Debian 12) or newer. A symbol the C library gained later would still name its version even when bound weakly (Rust's standard library binds glibc 2.39's `pidfd_spawnp` that way), and an older loader then warns at every start. The smoke test fails when any executable or library in the archive needs a newer glibc version (`tools/ci/check_glibc_floor.py`).

Our Rust code is built with profile-guided optimisation (`tools/dev/build_pgo.py`): an instrumented build, a training run (corpus sweeps, short `benchmarks/*.jai` programs, a `jaifmt` build, `jailint` over a stdlib subset, a scripted `jailsp` session), a merge, and an optimised rebuild. Only our code is profiled. On Linux x86-64, BOLT then reorders code (`--bolt`). Linux arm64, macOS arm64 and Windows x64 get PGO only. Windows arm64 gets a plain build because the profile runtime crashes there (`pgo_works()`), and macOS Intel gets one (`--no-pgo`, `pgo: false` in the matrix) because training on its slow runner exceeds the job timeout.

- Profiles must be merged by the `llvm-profdata` of rustc's LLVM (rustup `llvm-tools`), not the LLVM `jaic` links.
- The training programs import what an installation has, so `shipped_bindings()` first puts the folders of the `bindings` job beside the checkout's `bindings/any` (without `--bindings` it fills them, as `package_release.sh` does), then moves them to `target/pgo/dist/bindings`, which the archive takes instead of filling again. A sweep stops at the first module that is not there.
- PGO trains on everything. BOLT trains on a subset (`--bolt-stride 4`): the sweeps run every fourth case of each folder in id order (`jaic_sweep.py --every 4`), and `jailint` lints every fourth compiler regression. A new stride needs a comparison with full BOLT training first: instruction counts and wall time of the resulting `jaic` and `jailint`.
- Change the training in `train()` and `lsp_session()`; heavier training slows the release.
- Each training pass keeps its logs and a `summary.json` (commands, expected exits, durations, outcomes) in `<target-dir>/pgo/training/pgo/` (or `bolt/`); a new run clears them first. `completed` means the command exited 0, not that training covered everything.
- Training commands run in their own process group (a Job Object on Windows) killed on timeout or interruption. Programs that start another session are not covered.
- A failed step prints the last 16 KiB of its output (`--verbose` prints all). Any failed step (non-zero exit or timeout) stops the build before the optimised rebuild, so a broken workload can't ship a profile that misses code.
- The `jailint` training lints `LINT_TRAINING_PATHS` (generic containers, format and parsing modules, time and compression code), a subset of the stdlib: the whole of it is too slow on the Intel macOS runner and bindings and generated code add volume, not coverage. Both lint steps pass `--allow-incomplete`: some stdlib tests insert data that `jacket test` generates first, and some regression programs deliberately do not compile fully. The second step runs the examples and compiler regressions.
- To check process cleanup on Windows: `gh workflow run ci.yml --ref my-branch -f jobs=checks -f tier=fast -F pgo_processes=true` (runs `tools/ci/check_native_python.py` and the focused Python tests, without building the compiler).
- Locally: `python3 tools/dev/build_pgo.py --jobs 4`. Options: `--llvm dynamic|static|lazy|none`, `--bolt`, `--target`, `--out`, `--profile`. Tests: `tools/dev/test_build_pgo.py`.

## Release token

The `publish` job creates the GitHub release with the `RELEASE_TOKEN` secret, so the release shows the maintainer as its author. It fails when the secret is missing. The token is a fine-grained personal access token for `matteopolak/jacket` with **Contents: Read and write** and nothing else:

```sh
gh secret set RELEASE_TOKEN -R matteopolak/jacket
```

When it expires, make a new one and set the secret again. The other jobs use the workflow's own token.

## Cutting a release

1. Add `## [x.y.z] - YYYY-MM-DD` at the top of `CHANGELOG.md`: `### Highlights` (up to 12 one-liners; a release too small for them opens with one or two sentences instead, and one with them may open with a short note of up to two sentences, such as a greeting), then `### Added`, `### Changed` and `### Fixed`, each split by area (Language and compiler, Standard library, Bindings, Tools and editors) with `####` headings. Say what a user gains, with a measured figure where one exists. Keep it for users; no internals. End a line that comes from an issue with `(#N, @reporter)`. `tools/ci/check_changelog.py` (a repo check, and run by `just bump-version`) keeps the released sections as `origin/main` has them, apart from their links, and enforces the limits on unreleased notes:

   | Part | Limit |
   | --- | --- |
   | summary | only without Highlights: 2 sentences, 30 words |
   | bullet | 20 words, not counting link targets or the attribution |
   | table cell | 15 words |
   | highlights | 12 bullets |
   | sections | only Highlights, Added, Changed, Fixed, in that order |
   | groups | `#### Name` in Added, Changed or Fixed: one summary sentence, then the list. No `<details>`: Zulip shows it as text |

   Put the details in the linked docs. Use `###` or lower for subsections: the next level-two heading ends the extracted notes. Fenced examples do not define release sections. Inline code on its own line does not start a fence.
2. Alternatively, prepare notes under `## Unreleased` or `## [Unreleased]` (trailing whitespace is allowed; suffixes are not). Run `just bump-version X.Y.Z`; either heading becomes `## [X.Y.Z] - YYYY-MM-DD`. A prewritten section for that exact version is kept, including its date and notes. It edits the workspace version in `Cargo.toml`, the lock files and `CHANGELOG.md`, and regenerates `jaifmt/version.jai` and `editors/nvim/lua/jai/version.lua`. Leave `editors/vscode/package.json` alone: the workflow stamps it.
3. Commit, then `git tag -s vX.Y.Z -m 'Jacket X.Y.Z'` and `git push origin vX.Y.Z`.

A tag push publishes everything: the GitHub release, both extension stores, the Homebrew tap, the Scoop bucket and the Neovim mirror. A manual run publishes to the stores only with `publish_integrations`. Publishing runs once per tag, so `editor_version` names the version of the VSIX and the plugins of that run; it cannot release the editor alone for a published tag.

A forced tag update validates the release metadata but skips builds and publishing. To publish an unpublished tag after one, resume it from its own workflow revision, then confirm the build and publish jobs succeeded (a metadata-only run is not publication):

```sh
gh workflow run release.yml --ref vX.Y.Z -f tag=vX.Y.Z \
  -f publish_integrations=true -f editor_version=X.Y.Z
```

After a manual release run `release-smoke.yml` with `version=vX.Y.Z`; its automatic trigger accepts tag-push releases only. Never rebuild a published release or replace its archives and checksums.

`browser-release.yml` validates the browser bundle separately: it builds a native compiler and formatter first, because the formatting tests execute the real `jaifmt` through `JAIFMT`, then packages with that compiler. To validate a released compiler with updated workflow setup, dispatch the workflow from the fixed branch with `compiler_revision` set to the release's full commit SHA.

Gotchas:

- PGO roughly doubles the build. The job timeout is 90 minutes; shorten the work rather than raise it.
- Static LLVM needs its system libraries (`llvm-config --link-static --system-libs`, in the job log); the per-OS workarounds are in `release.yml` and [LLVM setup](../../maintainers/tools/llvm-setup.md).
- Windows builds with `+crt-static` for an explicit `rust_target`, because mixing C runtimes crashes `jaic`.
- A new platform needs a matrix row with its LLVM tarball and updates to every archive-name consumer above.

### The release command

`tools/release.py <step>` holds every release step; `release.yml` calls it per job. `--list` names the steps, `--help` after a step its options. Options default to the workflow's environment variables; secrets are read from the environment only.

| Step | What it does |
| --- | --- |
| `meta` | derives the job outputs from the tag, event and inputs |
| `notes TAG` | prints the `CHANGELOG.md` section of the tag |
| `published [--formula]` | whether a release exists that installers can install |
| `publish` | creates the GitHub release, or completes a draft; fails on a published one |
| `marketplace`, `open-vsx` | publish the VSIX |
| `homebrew` | pushes the rendered formula to the tap |
| `scoop` | pushes the rendered manifest to the bucket |
| `nvim-stamp`, `nvim-mirror` | stamp the version and manifest into `editors/nvim`, then mirror it to `matteopolak/jacket.nvim` |
| `portfolio` | `gh workflow run jacket-web.yml -R matteopolak/portfolio -f jai_ref=<tag> -f update_pointer=true`; run by the maintainer after the release |
| `all` | the publishing steps in order, for a release run by hand |

`portfolio` dispatches `jacket-web.yml` on the portfolio's default branch with `jai_ref=vX.Y.Z` and `update_pointer=true`; that workflow resolves the tag to a full compiler SHA, validates its bundle, then updates the deployment pointer.

`--dry-run` prints each command (secrets as `***`) and runs nothing. To add a step: a `step_<name>(args, shell)` function and a `step(...)` row in `build_parser`; run every command through `shell.run`; add it to `PUBLISHING` if `all` should run it; `tools/test_release.py` has the fakes.

## Toolchain manifest

The release includes `toolchain-manifest.json` next to `SHA256SUMS` (`tools/ci/toolchain_manifest.py`): `{"version": "0.20.0", "sha256": {"jacket-linux-x64.tar.gz": "<hex>", ...}}`. The VS Code extension and the Neovim plugin ship it and refuse any archive that doesn't match; a development build with none fetches the release's. To change the format, edit the script, `parseManifest` in `editors/vscode/src/toolchain.ts` and `parse_manifest` in `editors/nvim/lua/jai/install.lua`. All three tests read `editors/fixtures/`, so they can't drift.

## Installer test vectors

`tests/installers/vectors.json` holds the cases every installer must agree on: which archive each platform gets and which `SHA256SUMS` line formats are accepted or refused. It is read by `tools/ci/test_install_sh.py`, `tools/ci/test_install_ps1.ps1`, `editors/vscode/test/unit/toolchain.test.ts` and `editors/nvim/tests/install_spec.lua`. A new platform or checksum format goes in the file first, then into whichever installer fails.

## Build features and secrets

The `llvm` pin in `.github/pins.json`; `jaic-cli` features `dynamic-llvm` (default), `static-llvm`, `lazy-llvm`; `jaic-llvm` and `jaic-backend` features `dynamic`, `static`; secrets `HOMEBREW_TAP_TOKEN`, `SCOOP_BUCKET_TOKEN`, `VSCE_PAT`, `OVSX_PAT`, `NVIM_MIRROR_DEPLOY_KEY`.

## Requirements

GitHub-hosted runners, official LLVM release assets, conda-forge (Intel macOS), rustup's `llvm-tools`; `curl`/`wget`, `tar` and `sha256sum`/`shasum` on users' machines.
