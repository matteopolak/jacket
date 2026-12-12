# Postgres

`Extensions/Postgres` is a PostgreSQL client written from scratch over `Io` fibers: TLS startup, every password method a server asks for (SCRAM-SHA-256 and its channel-bound `-PLUS` form, MD5, cleartext), the extended and simple query protocols, structured server errors, and text and binary codecs for the common types. It is layer 1 of the [Postgres design](../postgres/design.md), under compile-time checked queries, migrations and the ORM. It is not available on wasm.

## Compared with other libraries

| | Postgres | [jai-postgres](https://github.com/rluba/jai-postgres) |
| --- | --- | --- |
| Implementation | protocol written in Jai over `Io` fibers | libpq bindings |
| Waiting | fiber-friendly | blocks the thread |
| Pool | yes | no |
| Pipelining, COPY | yes | no |
| LISTEN/NOTIFY, cancel | yes | no |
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

`benchmarks/compare/postgres` runs point selects, 1,000 single-row inserts in a transaction, and a fetch of 1,000 rows of 24 columns, and point selects over TLS, against a local server over loopback, so it measures the client and protocol rather than the network. Both clients send parameters and read results in binary. Only Postgres has the `point_select_prepared`, `bulk_insert_pipeline` and `bulk_insert_copy` cases. Single statements are level, because the time is the server round trip; the differences are in pipelining, COPY and wide-row decoding. See [library comparisons](../tools/library-comparisons.md) for the server setup.

## A first query

```jai
Pg :: #import "Extensions/Postgres";

Io.io_run(() {
    config, error := Pg.parse_config("postgres://app@localhost/app_dev?sslmode=require");
    db:, error = Pg.connect(config);
    if error.kind != .NONE { print("%\n", Pg.error_text(error)); return; }
    defer Pg.close(db);

    result:, error = Pg.query_dynamic(db, "select id, name from users where id > $1", 10);
    defer Pg.free(*result);
    for row: 0..result.row_count - 1 {
        id := Pg.get(*result, row, 0, s64);
        name := Pg.get(*result, row, "name", Pg.Nullable(string));
    }
});
```

## Connecting

`connect` runs on a fiber under one `Io.with_deadline(config.connect_timeout)`.

- A `host` that starts with `/` is a Unix socket directory, with no TLS.
- `connect` tries each host in `Config.hosts` until one logs in and passes `target_session_attrs`. Pools use the same path, so they follow a failover.
- **TLS.** The client sends `SSLRequest` and then handshakes, or uses `ssl_direct` with ALPN `postgresql`. `VERIFY_FULL` checks the host name by libpq's rules (`tls_name.jai`). `ssl_mode = .ALLOW` and `.PREFER` retry the other way, as libpq does.
- **Startup.** The client asks for `max_protocol_version` (default 3.0; `.LATEST` is 3.2) and accepts a downgrade down to `min_protocol_version`. It sets `client_encoding=UTF8`, `DateStyle=ISO` and `IntervalStyle=postgres`, which the text decoders rely on.
- **Authentication.** SCRAM verifies the server's signature before accepting `AuthenticationOk`. `-PLUS` binds to the server certificate hash. Cleartext passwords go only over TLS or with `allow_cleartext_password`. The PBKDF2 step is cached per process, so pool reconnects do not repeat it.
- **Errors.** `Pg_Error.kind` says where an error came from: `CONFIG`, `IO`, `TIMED_OUT`, `CANCELED`, `CLOSED`, `TLS`, `AUTH`, `PROTOCOL`, `SERVER`, `DECODE`, `USAGE` or `NOT_FOUND`. It is 40 bytes, because hot calls return it by value. The other server fields come from `Pg.error_fields(error)`. `code` is a `Sqlstate` enum (`error.code == .UNIQUE_VIOLATION`). An error owns nothing: its text lives in temporary storage and stays valid up to the next `reset_temporary_storage`, so there is nothing to free. A failure that leaves the stream out of step sets `connection.broken`.

## Queries

- `query_dynamic` sends Parse, Bind, Describe, Execute and Sync in one round trip, with text results. `query_binary` asks for binary results.
- `query_cached` and the typed queries use a named-statement cache.
- `execute_script` and `run_script` use the simple protocol. `run_script` reports each statement's result and handles COPY through `Script_Hooks`.
- `copy_in` and `copy_out` run COPY.
- `describe_statement` returns parameter and column types without running anything.
- The typed queries use the names `query`, `query_one` and `execute`, so the runtime calls are `query_dynamic`, `query_binary` and `execute_script`.

### Parameters

- Integers, bools and strings go as text with OID 0, so the server infers the type.
- Floats, bytea, uuid, dates, times and arrays go as binary with their OID. Arrays are one-dimensional.
- `Nullable(T)` with `null` sends NULL.

### Results

`Result` copies rows into one buffer. `get(*result, row, column, T)` decodes on demand, and everything it returns stays valid until `free`.

NULL into a non-`Nullable` type, or a value that does not fit, is a `.DECODE` error, never a silent zero.

- **JSON.** `json` and `jsonb` columns decode into `Sql_Json(T)` through the [Json](json.md) generated decoder, into `Json_Raw`, or into `string`. `result.json_options` (from `Config.json_options`) controls strictness. Decode errors name the column and jsonpath.
- **Enums.** A Jai enum maps to a Postgres enum by label. Labels that are not plain names are spelled like `__in_20progress`. `enum_member_name` and `enum_label` convert. [`generate`](../postgres/schema.md) writes these from the catalog.

### Statement cache

`statements.jai` keeps up to `statement_cache_size` (256) prepared statements per connection. They are named from a hash of the SQL and parameter types, and evicted least-recently-used.

- A hit that fails with `0A000` or `26000` is dropped and resent once.
- `plan = .CUSTOM` or `Config.statement_cache = .OFF` use the unnamed statement. Use this for PgBouncer before 1.21.
- `verify_statements` checks column counts and names against what a typed query was compiled against.

## Transactions

`transaction(pool_or_connection, [data,] body, options)` runs `body(tx, data) -> Pg_Error` between `BEGIN` and `COMMIT`.

- A body error, or a statement that failed while the body ignored it, rolls back.
- `40001` and `40P01` rerun the body up to `options.retries` times. `Transaction_Options` also sets `isolation` and `read_only`; `.{}` is a read-write transaction at the server's isolation level.
- It takes a procedure rather than `#code`, so two transactions in a scope do not collide.

```jai
error := Pg.transaction(pool, user_id, (tx: *Pg.Connection, id: s64) -> Pg.Pg_Error {
    _, error := Pg.query_dynamic(tx, "update users set seen = now() where id = $1", id);
    return error;
}, .{ isolation = .SERIALIZABLE, retries = 3 });
```

## Pool

`pool.jai` provides one pool per scheduler. There are no locks, so with `io_run_threads` create one pool per thread.

- `acquire` hands out the most recently used idle connection. It opens more up to `max_size`, and otherwise waits up to `acquire_timeout`.
- `release` rolls back an open transaction and closes broken or over-age connections.
- A background fiber enforces `idle_timeout`, `max_lifetime` and `min_idle`.

## Pipelining

`pipeline.jai` follows libpq's pipeline mode.

1. `pipeline_enter`.
2. Queue statements with `pipeline_query` and friends.
3. `pipeline_sync`.
4. Read with `pipeline_next_result`, which returns `.RESULT`, `.ERROR`, `.ABORTED` or `.SYNC`.

After an error, the server skips to the next sync point. A pipeline writes before it reads, so read results every few hundred KB of queued statements, or both sides can block. Synchronous calls fail with `USAGE` while a pipeline is active.

## LISTEN and NOTIFY

`notify.jai` and `listener.jai`:

- `wait_for_notification` takes the connection while it waits, so keep listening connections off the pool.
- `listen(pool, "a", "b")` takes a pool connection for good and queues notifications from a fiber. After a failure, it re-LISTENs on a new connection, backing off from 100 ms to 5 s.
- Notifications sent while disconnected are lost, as in Postgres. Re-read your table when `listener.reconnects` changes.

## Deadlines and cancel

A call under `Io.with_deadline` or `Io.cancel` returns `TIMED_OUT` or `CANCELED`. `recover_interrupted` keeps the connection usable. Inside `Io.with_grace(config.cancel_timeout)`, it opens a second connection, sends `CancelRequest`, and reads the main connection to `ReadyForQuery`. If that is too slow, the connection is marked broken. A statement that finished before the cancel arrived has taken effect.

## Message trace

`set_trace` (`trace.jai`) emits one line per protocol message in libpq's `PQtrace` format. `regress` masks OIDs and pids.

## Settings

- `Config` holds `host` and `hosts`, `port`, `user` (default `$USER`), `password`, `database`, `application_name`, `options`, `ssl_*` (mode, roots, client cert and key, CRL, SNI, TLS version range), `channel_binding`, protocol versions, `connect_timeout` (10 s), `cancel_timeout` (2 s), `statement_cache`, `statement_timeout`, `target_session_attrs`, `load_balance_hosts`, `require_auth`, `passfile`, `parameters`, `on_notice` and `json_options`. The source of truth is `config.jai`.
- `parse_config(text, use_environment := false)` reads libpq URIs and `host=db port=5432` strings with libpq's keywords and error texts, including the `PG*` environment variables and `~/.postgresql` files. Free with `free`.
- `Pool_Config` takes milliseconds, and a negative value turns a limit off: `max_size` 10, `min_idle` 0, `idle_timeout` 10 min, `max_lifetime` 30 min, `health_check_after` 30 s and `acquire_timeout` 30 s.
- Notices (`RAISE NOTICE`) go to `connection.on_notice`, which logs by default. Set `Config.on_notice` to catch notices during login.
- `#import "Extensions/Postgres"(TLS = false)` leaves out Tls and mbedTLS, for Unix-socket or cleartext programs.

## Tests

`stdlib/Extensions/Postgres/tests`:

- `offline.jai` needs no server (URLs, SQLSTATEs, UUIDs, numerics).
- `fake_server.jai` uses a scripted server and mutates its replies (bit flips, cuts, duplicated runs). A broken reply must give an error, never a crash or hang.
- `conformance/pipeline_traces.jai` replays libpq's pipeline scenarios and compares traces ([conformance](../postgres/conformance.md)).
- `server.jai` covers auth methods, TLS, Unix sockets, every type in both formats, errors, scripts, cancel, the pool, transactions, the statement cache, pipelines, notifications and protocol versions. It skips unless `JAI_PG_TEST_PORT` is set:

```sh
sh stdlib/Extensions/Postgres/tests/start_server.sh /tmp/pgtest 54329
# prints: export JAI_PG_TEST_PORT=54329 JAI_PG_TEST_SOCKET_DIR=/tmp/pgtest/socket
```

The script needs `initdb`, `pg_ctl` and `psql` (PostgreSQL 15 or later) on `PATH` or in `PG_BIN`.

## Benchmarks

`jacket bench --path stdlib/Extensions/Postgres` runs the cases in `benches/`. Setup goes before the `for b` loop, and inputs and results use `black_box`. The TPC-B cases start and stop a managed scratch server, load scale-1 tables and run eight clients in simple or prepared mode.

## Changing it

- **New type.** Add its OID to `Oid` and a branch to `decode` in `codecs.jai` for both formats. If it can be a parameter, also add:
  - a branch in `scalar_oid`, `put_scalar` and `param_of` in `encoders.jai`,
  - a name in `PLAIN_TYPES`,
  - for an array, the pair in `ARRAY_TYPES`,
  - a row in `test_values` in `tests/server.jai`.

  Arguments passed as `Any` are sent to the encoder written for their type, arrays of it included. A type outside that list is read from its type information in `encode_param`. The typed query macros pick the encoder from the argument's type at the call, in `argument_param`.
- **New pipeline step.** Add a `Pipeline_Step`, a `queue_*` function that writes its messages and calls `add_step`, and a case in `consume` saying which message ends it.
- **Traced message.** Add it to `trace_frontend` or `trace_backend` and compare against a `.trace` file.
- **New auth method.** Add a case in `answer_authentication` (`startup.jai`). Keep the rule that a method weaker than `channel_binding = .REQUIRE` allows fails before sending anything.
- **JSON decoding** is the `is_json(T)` and `Json_Raw` branches of `decode`. What a document may contain is Json's business.
- **Gotchas.** `cast(u32) at[0] << 24` casts the whole shift. Write `(cast(u32) at[0]) << 24`. A procedure that forwards `(string, ..Any)` to one call is treated as a formatter and warns about `$1`, so `query_dynamic` copies `args` to a local first.
