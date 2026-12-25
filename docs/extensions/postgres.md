# Postgres

`Extensions/Postgres` is a PostgreSQL client written from scratch over [Io](io-engine.md) fibers: TLS startup, every password method a server may ask for (SCRAM-SHA-256 and its channel-bound `-PLUS` form, MD5 and cleartext), the extended and simple query protocols, structured server errors and text and binary codecs for the common types. It's the bottom layer of the [Postgres design](../postgres/design.md), under compile-time checked queries, migrations and the ORM, and isn't available on wasm.

The program below connects to a local server with a `users` table holding the ids 10, 11 and 12, the last without a name:

```jai no_run
#import "Basic";
Io :: #import "Extensions/Io";
Pg :: #import "Extensions/Postgres";

main :: () {
    Io.io_run(() {
        config, error := Pg.parse_config("postgres://app@127.0.0.1:55432/app_dev?sslmode=disable");
        defer Pg.free(*config);
        db:, error = Pg.connect(config);
        if error.kind != .NONE { print("%\n", Pg.error_text(error)); return; }
        defer Pg.close(db);

        result:, error = Pg.query_dynamic(db, "select id, name from users where id > $1 order by id", 10);
        defer Pg.free(*result);
        for row: 0..result.row_count - 1 {
            id := Pg.get(*result, row, 0, s64);
            name := Pg.get(*result, row, "name", Pg.Nullable(string));
            print("% %\n", id, ifx name.null then "(null)" else name.value);
        }

        error = Pg.transaction(db, cast(s64) 10, (tx: *Pg.Connection, id: s64) -> Pg.Pg_Error {
            _, error := Pg.query_dynamic(tx, "update users set seen = now() where id = $1", id);
            return error;
        }, .{ isolation = .SERIALIZABLE, retries = 3 });
        print("%\n", error.kind);

        _, error = Pg.query_dynamic(db, "insert into users values ($1, $2)", 10, "again");
        print("% %\n", error.kind, error.code);
    });
}
```

```text
11 grace
12 (null)
NONE
SERVER UNIQUE_VIOLATION
```

## Connecting

`connect` runs on a fiber under `Io.with_deadline(config.connect_timeout)`. It tries each host in `Config.hosts` until one logs in and passes `target_session_attrs`, which pools share and so follow a failover, and a `host` starting with `/` is a Unix socket directory, without TLS. For TLS the client sends `SSLRequest` then handshakes, or uses `ssl_direct` with ALPN `postgresql`; `VERIFY_FULL` checks the host name by libpq's rules (`tls_name.jai`), `VERIFY_CA` checks only the chain and so needs a root certificate (`sslrootcert` or `~/.postgresql/root.crt`), and `ssl_mode` `.ALLOW` and `.PREFER` retry the other way as libpq does. Startup asks for `max_protocol_version` (3.0 by default, `.LATEST` being 3.2), accepts a downgrade to `min_protocol_version` and sets `client_encoding=UTF8`, `DateStyle=ISO` and `IntervalStyle=postgres`, which the text decoders rely on. SCRAM verifies the server's signature before accepting `AuthenticationOk`, `-PLUS` binds to the certificate hash, cleartext passwords go only over TLS or with `allow_cleartext_password`, and PBKDF2 results are cached per process so a pool's reconnects don't repeat them.

`Pg_Error.kind` says where an error came from (`CONFIG`, `IO`, `TIMED_OUT`, `CANCELED`, `CLOSED`, `TLS`, `AUTH`, `PROTOCOL`, `SERVER`, `DECODE`, `USAGE` or `NOT_FOUND`) and `code` is a `Sqlstate` enum; `Pg.error_fields(error)` has the server's other fields. The struct is 40 bytes because hot calls return it by value and it owns nothing: its text lives in temporary storage until the next `reset_temporary_storage`. A failure that leaves the stream out of step sets `connection.broken`.

## Queries

`query_dynamic` sends Parse, Bind, Describe, Execute and Sync in one round trip with text results, `query_binary` asks for binary ones, `query_cached` and the typed queries use a named statement cache, `execute_script` and `run_script` use the simple protocol (`run_script` reporting each statement and handling COPY through `Script_Hooks`), `copy_in` and `copy_out` run COPY and `describe_statement` returns parameter and column types without running anything. A query function given a COPY to or from the client returns a `.USAGE` error and the connection stays usable. The names `query`, `query_one` and `execute` belong to the typed queries. Integers, bools and strings are sent as text with OID 0 so the server infers the type, floats, bytea, uuid, dates, times and one-dimensional arrays as binary with their OID, and a null `Nullable(T)` as NULL.

`Result` copies rows into one buffer, `get(*result, row, column, T)` decodes on demand and everything it returns stays valid until `free`. NULL into a non-`Nullable` type, or a value that doesn't fit, is a `.DECODE` error rather than a zero. `json` and `jsonb` columns decode into `Sql_Json(T)` through [Json](json.md)'s generated decoder, into `Json_Raw` or into `string`, `result.json_options` (from `Config.json_options`) setting strictness and errors naming the column and jsonpath. A Jai enum maps to a Postgres enum by label, labels that aren't identifiers being spelled like `__in_20progress` (`enum_member_name` and `enum_label` convert), and [`generate`](../postgres/schema.md) writes them from the catalog.

`statements.jai` keeps up to `statement_cache_size` (256) prepared statements per connection, named from a hash of the SQL and parameter types and evicted least recently used. A hit failing with `0A000` or `26000` is dropped and resent once, `plan = .CUSTOM` or `Config.statement_cache = .OFF` use the unnamed statement (for PgBouncer before 1.21), and `verify_statements` checks column counts and names against what a typed query was compiled against.

## Transactions and pools

`transaction(pool_or_connection, [data,] body, options)` runs `body(tx, data)` between `BEGIN` and `COMMIT`, rolling back on a body error or a failed statement the body ignored, and rerunning it up to `options.retries` times on `40001` and `40P01`. `Transaction_Options` also sets `isolation` and `read_only`, `.{}` being read-write at the server's level. It takes a procedure rather than `#code`, so two transactions in one scope don't collide.

`create_pool(config, settings)` returns a `*Pool` and must be called on a fiber. A pool has no locks and belongs to the scheduler thread that made it, so with `io_run_threads` make one per thread ([with the Http server](#with-the-http-server)); using another thread's pool is an assertion failure. `acquire` hands out the most recently used idle connection, opens more up to `max_size` and otherwise waits up to `acquire_timeout`, `release` rolls back an open transaction and closes broken or over-age connections, what a borrower set on the session (settings, role, `listen`s, advisory locks, temporary tables, cursors) is undone by statements sent with the next borrower's first request, so it costs no extra round trip, while the library's prepared statements stay, and a background fiber enforces `idle_timeout`, `max_lifetime` and `min_idle`.

### With the Http server

[`serve`](http-server.md#serving) runs one scheduler per thread, so each thread needs its own pool. Keep the pool in the scheduler's local storage and create it on the thread's first request:

```jai no_run
#import "Basic";
#import "Extensions/Http";
Io :: #import "Extensions/Io";
Pg :: #import "Extensions/Postgres";

config: Pg.Config;
pool_key: u8; // its address is the key

scheduler_pool :: () -> *Pg.Pool, Pg.Pg_Error {
    pool := cast(*Pg.Pool) Io.scheduler_local(*pool_key);
    if pool return pool, .{};

    error: Pg.Pg_Error;
    pool, error = Pg.create_pool(config, .{ max_size = 4 });
    if error.kind == .NONE Io.set_scheduler_local(*pool_key, pool, null);

    return pool, error;
}

user_count :: () -> string, Http_Error {
    pool, error := scheduler_pool();
    if error.kind != .NONE return "", internal_error("%", Pg.error_text(error));

    db:, error = Pg.acquire(pool);
    if error.kind != .NONE return "", internal_error("%", Pg.error_text(error));
    defer Pg.release(pool, db);

    result:, error = Pg.query_dynamic(db, "select count(*) from users");
    defer Pg.free(*result);
    if error.kind != .NONE return "", internal_error("%", Pg.error_text(error));

    return tprint("%", Pg.get(*result, 0, 0, s64)), .{};
}

main :: () {
    error: Pg.Pg_Error;
    config, error = Pg.parse_config("", use_environment = true);
    if error.kind != .NONE {
        print("%\n", Pg.error_text(error));
        return;
    }

    app: App;
    get(*app, "/users/count", user_count);
    serve(*app);
}
```

The server can open `max_size` connections for each thread, so keep that product below the server's `max_connections`. The drop procedure is null because it runs outside any fiber, where the pool cannot say goodbye to the server. The connections close when the process exits.

## Pipelines, notifications and cancel

`pipeline.jai` follows libpq's pipeline mode: `begin_pipeline`, queue statements with `query_dynamic` and friends, `sync` and read with `next_result`, which returns `.RESULT`, `.ERROR`, `.ABORTED` or `.SYNC`. After an error the server skips to the next sync point. A pipeline writes before it reads, so read every few hundred kilobytes of queued statements or both sides can block, and synchronous calls fail with `USAGE` while one is active.

`wait_for_notification` takes its connection while waiting, so keep listeners off the pool. `listen(pool, "a", "b")` takes a pool connection for good and queues notifications from a fiber, re-LISTENing on a new one after a failure with backoff from 100 ms to 5 s; notifications sent meanwhile are lost, as in Postgres, so re-read your table when `listener.reconnects` changes.

A call under `Io.with_deadline` or `Io.cancel` returns `TIMED_OUT` or `CANCELED`, and `recover_interrupted` keeps the connection usable: within `Io.with_grace(config.cancel_timeout)` it opens a second connection, sends `CancelRequest` and reads the first to `ReadyForQuery`, marking it broken if that's too slow. A statement that finished before the cancel arrived has taken effect. `set_trace` emits one line per protocol message in libpq's `PQtrace` format, and `regress` masks OIDs and pids.

## Settings

`Config` holds `host` and `hosts`, `port`, `user` (default `$USER`), `password`, `database`, `application_name`, `options`, the `ssl_*` settings (mode, roots, client certificate and key, CRL, SNI, TLS versions), `channel_binding`, protocol versions, `connect_timeout` (10 s), `cancel_timeout` (2 s), `statement_cache`, `statement_timeout`, `target_session_attrs`, `load_balance_hosts`, `require_auth`, `passfile`, `parameters`, `on_notice` and `json_options`, as listed in `config.jai`. `parse_config(text, use_environment)` reads libpq URIs and `host=db port=5432` strings with libpq's keywords and error texts, and, as libpq does, the certificate files in `~/.postgresql`; the `PG*` variables fill in missing keywords only when `use_environment` is set. `service` and `requirepeer` are errors, and `sslmode=verify-full` with `hostaddr` also needs a `host`. Free the result with `free`. `Pool_Config` takes milliseconds, a negative value turning a limit off: `max_size` 10, `min_idle` 0, `idle_timeout` 10 min, `max_lifetime` 30 min, `health_check_after` 30 s and `acquire_timeout` 30 s. Notices go to `connection.on_notice`, which logs by default, and `Config.on_notice` catches those during login. `#import "Extensions/Postgres"(TLS = false)` leaves out Tls and mbedTLS for Unix socket or cleartext programs.

## Other libraries and benchmarks

| | Postgres | [jai-postgres](https://github.com/rluba/jai-postgres) |
| --- | --- | --- |
| Implementation | protocol written in Jai over `Io` fibers | libpq bindings |
| Waiting | fiber-friendly | blocks the thread |
| Pool | yes | no |
| Pipelining | yes | libpq's calls, bound on Windows only |
| COPY | yes | libpq's calls, no wrapper |
| LISTEN/NOTIFY, cancel | yes | libpq's calls, no wrapper |
| Arrays, json, intervals | yes | no |

<!-- bench-results:postgres -->
| Workload | jacket | libpq |
| --- | --- | --- |
| point_select | 34.3 us | 34.3 us 1.00x |
| point_select_prepared | 22.5 us | n/a |
| point_select_tls | 37.5 us | 38.4 us 1.02x |
| bulk_insert | 25.5 ms | 26.2 ms 1.03x |
| bulk_insert_pipeline | 6.62 ms | n/a |
| bulk_insert_copy | 1.98 ms | n/a |
| wide_fetch | 946 us | 1.3 ms 1.37x |

Time per iteration; the ratio is to jacket, lower is faster. Apple M5, 16 GB, macOS 27.2; 2026-12-02; jacket f93816aee; `library_compare.py postgres --libraries jacket,libpq`.
<!-- /bench-results:postgres -->

`benchmarks/compare/postgres` runs point selects, over TLS too, 1,000 single-row inserts in a transaction and a fetch of 1,000 rows of 24 columns against a local server over loopback, so it measures client and protocol rather than network, both clients sending parameters and reading results in binary. Only Postgres has the prepared, pipelined and COPY cases. Single statements are level because the time is the round trip, and the difference is in pipelining, COPY and decoding wide rows. `jacket bench --path stdlib/Extensions/Postgres` runs the cases in `benches/`, the TPC-B ones starting and stopping a managed scratch server, loading scale-1 tables and running eight clients in simple or prepared mode.
