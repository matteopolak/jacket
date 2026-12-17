# Changing Managed PostgreSQL

Notes for changing the code behind [Managed PostgreSQL](../../../postgres/managed.md).

## Making a change

- **Bump a release.** Take the new tag and get each asset's digest from its `.sha256`. Check it against `gh api repos/theseus-rs/postgresql-binaries/releases/tags/<tag> --jq '.assets[] | [.name,.digest]'`. Replace the rows in `MANAGED_ARCHIVES` and `MANAGED_VERSION`. For a new major, update the major check in `check_server`. Run `tests/managed.jai` with `JAI_PG_TEST_MANAGED=1`. Each major gets its own cluster folder.
- **Add a platform.** Add it to `managed_triple_for`, and add a row per release in `MANAGED_ARCHIVES`.
- **Server settings.** Edit `managed_conf`, or pass `extra_conf`.
- A data folder with `PG_VERSION` but no marker is refused, because it is someone's cluster or an interrupted `initdb`. Delete it.
- Starts take a lock on the file `<data_dir>.lock`, so processes starting the same data folder take turns. The system drops the lock when its holder ends. A start that waits more than 10 minutes gives up and names the file.
- Windows unpacks with System32's `tar.exe`.

## What it relies on

- `tar` on `PATH`.
- Network access to `github.com` on the first run.
- `Extensions/File` (cache folder, lock, temporary folders), `Extensions/Http`, `Extensions/Digest` and `Extensions/System`.
- The binaries from [theseus-rs/postgresql-binaries](https://github.com/theseus-rs/postgresql-binaries).

Tests are in `tests/managed.jai`. They are pure checks by default, and `JAI_PG_TEST_MANAGED=1` downloads and starts a real server.
