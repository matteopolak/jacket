# Managed PostgreSQL

`stdlib/Extensions/Postgres/managed.jai` starts a private, throwaway PostgreSQL server with no setup. It downloads pinned binaries once, verifies them, caches them per user, creates a cluster and starts it. The compile-time describe service uses it when a project has no database URL and managed mode is on.

```jai
settings: Pg.Managed_Settings;
server, error := Pg.start_managed(settings);
if error { print("%\n", error); return; }
defer Pg.stop_managed(*server);

Io.io_run(() { db, pg_error := Pg.connect(server.config); ... });
```

`stop_managed` runs `pg_ctl stop -m fast`. It only stops a server this process started, unless `force` is set. The data folder stays, so the next start skips `initdb`.

## Settings and environment

`Managed_Settings` has these fields: `version`, `cache_dir`, `data_dir`, `socket_dir`, `port`, `timeout_seconds`, `extra_conf`.

Pinned versions: 15.19.1, 16.15.1, 17.11.1 (the default) and 18.6.1.

```toml
[postgres]
managed = true
managed-version = "16.15.1"
```

Environment variables win over `jacket.toml`:

- `JACKET_PG_MANAGED`: `0` turns managed mode off.
- `JACKET_PG_MANAGED_VERSION`
- `JACKET_PG_MANAGED_CACHE`

Cache folder:

- Linux: `$XDG_CACHE_HOME/jacket/postgres` or `~/.cache/jacket/postgres`
- macOS: `~/Library/Caches/jacket/postgres`
- Windows: `%LOCALAPPDATA%\jacket\postgres`

The data folder is `<cache>/cluster-<major>`.

## Use at compile time

[Typed queries](typed-queries.md) pick the managed server when there is no URL, `JACKET_PG_OFFLINE` is unset and managed mode is on. The pg tool's `prepare`, `check`, `generate` and `diff` follow the same rule. A good cache entry still wins, and only a miss starts the server.

- **Migrations are required.** A managed server starts empty, so its schema comes from `db/migrations`. With none, a miss is a compile error.
- **Two steps.** The first start downloads the binaries, which can take longer than a service request may take. The build calls `prepare_managed` (download, `initdb`) once. The describe service only calls `start_managed`.
- **The service owns the server.** It starts the server on first need and does not stop it on exit, which is why the next build is quick. Stop it with `pg_ctl stop -D <cache>/cluster-<major>`.

## How a server starts

1. `managed_triple()` picks the release asset from `OS` and `CPU`. On Linux it picks musl when `/lib/ld-musl-*.so.1` exists.
2. `ensure_binaries` looks in `<cache>/<version>-<triple>/bin/pg_ctl`. If that is missing, it downloads the archive from `theseus-rs/postgresql-binaries` with `Http.download` (so the build needs `Extensions/Tls`, which `Postgres`'s `TLS` parameter leaves out when false). It checks the archive against the SHA-256 committed in `MANAGED_ARCHIVES`, never one fetched with it. It unpacks with `Extensions/Archive` into a temporary folder in the cache and renames that into place.
3. `start_managed` runs `initdb` (trust auth, UTF-8, C locale) and leaves a `.jacket-managed` marker. It rewrites `jacket.conf` on every start with the port, fast and unsafe settings (`fsync = off` and friends) and `Managed_Settings.extra_conf`.
4. If `pg_ctl status` says a server already runs on the data folder, that server is reused. Otherwise it runs `pg_ctl start -w`.
5. The server listens on a Unix socket only, or on `127.0.0.1` on Windows. The socket goes in a short `/tmp/jacket-pg-<hash>` folder if the path would be too long. `Managed_Server.config` connects as `postgres` without TLS.
