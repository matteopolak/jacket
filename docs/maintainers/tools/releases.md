# Releases and installers

A release is six archives, `jacket-<platform>.tar.gz` (`.zip` on Windows) for macOS, Linux and Windows on x86-64 and arm64, published on GitHub by `release.yml` when a `v*` tag is pushed. Every install channel installs these archives, and reads versions and checksums from the release itself, so nothing is kept by hand.

## Cutting a release

1. Write the notes. Either add `## [x.y.z] - YYYY-MM-DD` at the top of `CHANGELOG.md`, or collect them under `## Unreleased` and let the next step date them.
2. Run `just bump-version X.Y.Z`. It sets the version in `Cargo.toml`, the lock files, `jaifmt` and the Neovim plugin. The workflow stamps the VS Code extension's version itself.
3. Commit, then `git tag -s vX.Y.Z -m 'Jacket X.Y.Z'` and `git push origin vX.Y.Z`.

A tag push publishes everything: the GitHub release, both extension stores, the Homebrew tap, the Scoop bucket and the Neovim mirror. A run started by hand publishes to the stores only with `publish_integrations`. Publishing runs once per tag, so the editor plugins can't be released alone for a tag that is already out. Never rebuild a published release or replace its archives, because Homebrew, Scoop and the editors pin their hashes.

A forced tag update checks the metadata but skips building and publishing. To publish an unpublished tag after one, run the workflow from the tag and confirm that the build and publish jobs succeeded:

```sh
gh workflow run release.yml --ref vX.Y.Z -f tag=vX.Y.Z \
  -f publish_integrations=true -f editor_version=X.Y.Z
```

After a manual release, run `release-smoke.yml` with `version=vX.Y.Z`.

## Release notes

The release body is the tag's section of `CHANGELOG.md`. It has up to four level-three sections in this order, each split by area (Language and compiler, Standard library, Bindings, Tools and editors) with `####` headings:

- `### Highlights`, up to 12 one-line bullets
- `### Added`
- `### Changed`
- `### Fixed`

Say what a user gains and keep internals out. End a line that comes from an issue with `(#N, @reporter)`. `tools/ci/check_changelog.py` runs with the repository checks, keeps released sections as they are on `origin/main`, and enforces the limits:

| Part | Limit |
| --- | --- |
| bullet | 20 words, not counting link targets or the attribution |
| table cell | 15 words |
| summary above the sections | only without Highlights: 2 sentences, 30 words |

Put detail in the linked docs. Don't use `<details>`, which Zulip shows as text.

## Announcements

Each stable release is posted once to the `announcements` channel on Zulip. Running the "announce release on Zulip" workflow by hand with a tag posts to `test` instead; to rewrite an earlier announcement after editing the notes, set `channel` to `announcements` and tick `update`. To print a message locally:

```sh
GITHUB_REPOSITORY=matteopolak/jacket tools/ci/announce_release.py --tag vX.Y.Z --dry-run
```

## The release command

`tools/release.py <step>` holds every release step, and `release.yml` calls it from each job. `--list` names the steps, `--help` after a step lists its options, and `--dry-run` prints the commands without running them. A new step is a function and a row in the step table, with its fake in `tools/test_release.py`.

## How a release is built

`release.yml` calls `release-leg.yml` once per platform. A leg is two jobs so that neither reaches the 90-minute limit: one fills the libraries jacket ships built, and the other builds the tools and packages the archive (`tools/ci/package_release.sh`, which lists what goes into it). Shorten the work rather than raise the limit. Before publishing, every archive is smoke-tested from outside the checkout and installed on clean machines by `clean-install.yml`, which you can also run on an earlier run's archives:

```sh
gh workflow run clean-install.yml -f run_id=<run> -f version=X.Y.Z
```

A dry run of `release.yml` (started by hand with no tag) builds every archive without publishing it.

The release tools are built with profile-guided optimisation by `tools/dev/build_pgo.py`, and Linux x86-64 also gets BOLT. Windows arm64 gets a plain build because the profile runtime crashes there, and Intel macOS gets one because training on its runner takes too long. Linux archives are built on Ubuntu 22.04 so that they need no newer glibc than 2.35, which the smoke test checks.

A packaged binary finds the standard library beside itself, or where `JAIC_STDLIB` points. Nothing about the build machine is compiled into it.

## Install channels

The commands users run are on the [install page](../../tools/install.md). When you change them:

- Each consumer spells the archive names itself: `install.sh`, `install.ps1`, the VS Code extension, the Neovim plugin, the Homebrew and Scoop templates, `tools/dev/render_packages.py`, setup-jacket and the smoke test. A new or renamed platform changes them all, plus a row in the release matrix.
- The installers must agree on which archive each platform gets and which `SHA256SUMS` lines they accept. The shared cases are in `tests/installers/vectors.json`, so add a case there first.
- Homebrew and Scoop are rendered from `packaging/` by `tools/dev/render_packages.py` and pushed after publishing.
- There is no winget package, because Defender rejects unsigned binaries there.
- The VS Code extension downloads the toolchain itself, and `jacket upgrade` points Homebrew and Scoop installs at their own update commands.

`flake.nix` builds the same layout from source with nixpkgs' LLVM. Anything `jaic` reads at run time has to be in the `fileset` of `nix/toolchain.nix` and copied in `postInstall`, and `flake.lock` must be current for the `nix` job to pass.

### Toolchain manifest

The release also carries `toolchain-manifest.json`, which the editor plugins use to verify what they download. Its format is described in `tools/ci/toolchain_manifest.py`; changing it means changing both plugins, and `editors/fixtures/` tests all three.

## The docs site

https://jacket.matteopolak.com is `jacket doc` on the root `jacket.toml`, served by GitHub Pages and built by `docs-pages.yml`. A release runs that workflow, attaches the site as `jacket-docs-<version>.tar.gz` and deploys it once the release is published. To ship a site fix before the next release, build `main` under the released version:

```sh
gh workflow run docs-pages.yml -f ref=main -f version=<version> -f source_ref=v<version>
```

Add `-f deploy=false -f browser_checks=true` to check a branch, and never deploy a development branch to check it. After deploying, open the home page, a guide, a module and a missing path, since a green build doesn't prove the public site serves it.

The repository's Pages source is "GitHub Actions" with the custom domain, and the `github-pages` environment allows `main` and `v*` tags. After tagging a release, run `tools/generators/generate_doc_since.py` and commit the file it updates, which gives the site its "since" labels.

## Release token

The `publish` job creates the GitHub release with the `RELEASE_TOKEN` secret, so the release shows the maintainer as its author, and fails when the secret is missing. It is a fine-grained personal access token for `matteopolak/jacket` with **Contents: Read and write** and nothing else:

```sh
gh secret set RELEASE_TOKEN -R matteopolak/jacket
```

When it expires, make a new one and set the secret again. The other jobs use the workflow's own token.
