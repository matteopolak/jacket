# A managed server

Typed queries need a PostgreSQL server to describe them, and tests need one to run against. In managed mode jacket provides it: it downloads a PostgreSQL release once, checks it, creates a private cluster and starts a server on it. Nothing has to be installed, and no port is opened to the network.

## For compiling

Turn it on in `jacket.toml`, or with `JACKET_PG_MANAGED=1`:

```toml
[postgres]
managed = true
```

With that and no database URL, [typed queries](typed-queries.md) are described in the managed server, and so are the pg tool's `prepare`, `check`, `generate` and `diff`. An answer already in `db/queries` is still used first, so the server only starts for a query that is new or out of date. It starts empty and gets its schema from `db/migrations`, so a project without migrations gets a compile error. The server is left running for the next build.

A build can't yet download PostgreSQL by itself: on a machine with an empty cache it fails, at present with a confusing `stack overflow` error from inside `Pg.query`. Fetch the release first by running this program once:

```jai fragment
#import "Basic";
Pg :: #import "Extensions/Postgres";

main :: () {
    error := Pg.prepare_managed(.{});
    if error print("%\n", error);
}
```

```sh
jacket run fetch.jai
```

## In a program

`start_managed` does the same for a running program, downloading if it has to:

```jai fragment
#import "Basic";
Io :: #import "Extensions/Io";
Pg :: #import "Extensions/Postgres";

using Pg; // `for` over rows looks for its `for_expansion` here

main :: () {
    settings: Pg.Managed_Settings;
    server, error := Pg.start_managed(settings);
    if error {
        print("%\n", error);
        return;
    }
    defer Pg.stop_managed(*server);

    Io.io_run(show_version, server.config);
}

show_version :: (config: Pg.Config) {
    db, error := Pg.connect(config);
    if error.kind != .NONE {
        print("%\n", Pg.error_text(error));
        return;
    }
    defer Pg.close(db);

    rows, failure := Pg.query(db, "select version() as \"version!\"");
    if failure.kind != .NONE {
        print("%\n", Pg.error_text(failure));
        return;
    }

    for rows print("%\n", it.version);
}
```

`stop_managed` stops a server that this process started, and leaves one that was already running alone unless you pass `force`. The data stays on disk either way, so the next start is quick.

`Managed_Settings` picks the release (`version`), the folders (`cache_dir`, `data_dir` and `socket_dir`), the `port`, how long to wait for the server (`timeout_seconds`) and extra lines for its configuration (`extra_conf`). The server runs with `fsync` and `synchronous_commit` off, which is fast and loses data in a crash, so keep nothing in it that you want back.

It listens on a Unix socket, or on `127.0.0.1` on Windows, and accepts the user `postgres` without a password. PostgreSQL's `initdb` refuses to run as root, so in a container, use an ordinary user.

## Versions and folders

The releases that can be run are 15.19.1, 16.15.1, 17.11.1 (the default) and 18.6.1, from [theseus-rs/postgresql-binaries](https://github.com/theseus-rs/postgresql-binaries), each checked against a SHA-256 kept in `managed.jai`. To use another than the default:

```toml
[postgres]
managed = true
managed-version = "16.15.1"
```

The variables `JACKET_PG_MANAGED_VERSION` and `JACKET_PG_MANAGED_CACHE` set the release and the cache folder, and `JACKET_PG_MANAGED=0` turns managed mode off whatever `jacket.toml` says. The cache is `jacket/postgres` in your user's cache folder (`~/.cache` or `$XDG_CACHE_HOME` on Linux, `~/Library/Caches` on macOS, `%LOCALAPPDATA%` on Windows), and holds the releases and a `cluster-17` folder, or the like, for each major version. To stop a server that was left running:

```sh
cache=~/.cache/jacket/postgres
"$cache"/17.11.1-*/bin/pg_ctl stop -D "$cache/cluster-17"
```
