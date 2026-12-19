# Test data

Published test suites and large generated case files are not committed, with one exception: Markus Kuhn's 23 KB UTF-8 stress test, whose license allows it, is kept in the tree. Each is fetched on demand, checked against a pin and written to `target/<suite>-conformance/` (or `JACKET_OUTPUT_DIR`), where the tests read it. Only small hand-written tests, tiny fixtures a test explains and tables the library needs at run time stay in the tree.

## Fetching

`jacket test` fetches what the selected tests need before it runs them. To fetch everything by hand:

```sh
PYTHONPATH=tools python3 tools/portable/build_portable.py data
```

The tests that draw text (`--needs test_font`) read the font at `JAIC_TEST_FONT_PATH`; `PYTHONPATH=tools python3 tools/conformance/font/fetch.py` unpacks the pinned DejaVu Sans and prints its path.

One suite alone: `PYTHONPATH=tools python3 tools/conformance/fetch.py json` (`fetch.py list` names the suites; each suite's own `fetch.py` also runs on its own). A test whose data is missing fails with that command; it never passes without its data. Without a network, the run stops with the download that failed. Once a download is in the cache, no network is needed.

Downloads are kept in `$XDG_CACHE_HOME/jaic/` (`~/.cache/jaic/` by default), the same cache as the other pinned downloads. Delete a file there to download it again.

## Generated cases

Cases a script makes from a format's description (`tools/conformance/image/generate.py` for the PNG, GIF and ICO cases of Image) are written to the same folder when a test that reads them is selected, and the test inserts them at compile time (`#insert #run read_entire_file(output_path(...))`). They are not committed.

## Pins

`tools/test-data.toml` has one table per source. Every fetcher reads its pin through `tools/toolkit/test_data.py`; no script holds a commit or a digest.

```toml
[json-test-suite]
repo = "nst/JSONTestSuite"
commit = "1ef36fa01286573e846ac449e8683f8833c5b26a"
path = "test_parsing"
license = "MIT"

[utf8-stress-test]
file = "stdlib/Extensions/Text/tests/fixtures/utf8/UTF-8-test.txt"
sha256 = "b51cfe9a8d2689c90b10a13a3624092d546e0837c6ff835b6e5d713c5749c8c6"
license = "CC-BY-4.0"
```

- `repo` and `commit`: a GitHub repository at one commit. The commit fixes the content, so no digest is needed.
- `url` and `sha256`: a plain download, checked against the digest. A download that does not match stops the run.
- `file` and `sha256`: a third-party file committed to the repository with its license with its license text beside it. Nothing is downloaded; the fetcher checks the file against the digest. A file that does not match stops the run.
- `license`: required; the notice goes in [third-party material](../../third-party.md).
- `path`: the folder of the repository the suite uses.
- `tag`: the release the commit belongs to; the update check follows releases instead of the default branch.
- `follow = false`: the update check skips the entry (a toolchain release's test data that is not tracked).
- Other keys (`files`, `large_files`) are read by the one fetcher that needs them.
- `version`, `feed`, `tag_prefix`, `tag_pattern`, `series`: how the update check finds newer releases of a `url` entry (below).

Every fetcher reads its pins from this file, including PostgreSQL, WebSocket, Protobuf schemas, Unicode, the benchmark inputs and the image corpora. What stays beside the fetchers is not a pin: `tools/protobuf_schemas/schemas.json` says which files each set takes and the digest of the result, and the image manifests hold the digest of every file (the inventory their gates check). Sources those digests describe have `follow = false`, so they move by hand with them.

## Keeping pins current

The scheduled report lists each `repo` source whose upstream has a newer release (with `tag`) or a newer commit on the default branch, at least 14 days old, on the wiki's [Scheduled checks](scheduled-checks.md) page.

```sh
PYTHONPATH=tools:tools/ci python3 tools/ci/check_test_data.py            # list what is behind
PYTHONPATH=tools:tools/ci python3 tools/ci/check_test_data.py --update   # move the entries to the newest
```

A `url` entry is checked when it has a `feed` and the `version` its `url` spells:

```toml
[websockets]
url = "https://files.pythonhosted.org/.../websockets-15.0.1-py3-none-any.whl"
sha256 = "..."
version = "15.0.1"
feed = "pypi:websockets"
```

- `pypi:<project>`: the newest release with a file named like the current one. The file's url and sha256 come from PyPI.
- `github-release:<owner/repo>`: the repository's releases; `tag_prefix` is dropped from the tag to get the version.
- `github-tags:<owner/repo>`: its tags matching `tag_pattern` (a regular expression whose groups are joined with `.`), within `series`.

For the last two, `--update` replaces the version in the `url`, downloads the file and writes its sha256. An entry with no feed is never reported.

`--update` rewrites `tools/test-data.toml` only; run the suite afterwards, as a newer suite can have cases the module does not pass yet. Entries without a feed change by hand.

## In CI

The pinned-downloads cache (`.github/actions/pinned-downloads-cache`) keeps `~/.cache/jaic` between runs, keyed by the job, its matrix leg, the fetch scripts and `tools/test-data.toml`, saved from `main` only. A leg with no entry of its own restores the newest entry of any leg of the same job, and the downloader fetches only the files missing from it. Small texts a test reads (the RFCs) are committed as `file` entries instead, so a cold cache never needs their host. Per-push jobs run the suites listed above; large suites run a sample there and in full nightly (a suite's page says which).
