# Changing Postgres

Notes for changing the code behind [Postgres](../../../extensions/postgres.md).

## Making a change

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

## Tests

`stdlib/Extensions/Postgres/tests`:

- `offline.jai` needs no server (URLs, SQLSTATEs, UUIDs, numerics).
- `fake_server.jai` uses a scripted server and mutates its replies (bit flips, cuts, duplicated runs). A broken reply must give an error, never a crash or hang.
- `conformance/pipeline_traces.jai` replays libpq's pipeline scenarios and compares traces ([conformance](../../../postgres/conformance.md)).
- `server.jai` covers auth methods, TLS, Unix sockets, every type in both formats, errors, scripts, cancel, the pool, transactions, the statement cache, pipelines, notifications and protocol versions. It skips unless `JAI_PG_TEST_PORT` is set:

```sh
sh stdlib/Extensions/Postgres/tests/start_server.sh /tmp/pgtest 54329
# prints: export JAI_PG_TEST_PORT=54329 JAI_PG_TEST_SOCKET_DIR=/tmp/pgtest/socket
```

The script needs `initdb`, `pg_ctl` and `psql` (PostgreSQL 15 or later) on `PATH` or in `PG_BIN`.
