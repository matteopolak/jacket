# Conformance and load tests

The client has its own tests, and is also held to PostgreSQL's. Their test suites drive a server through `psql` and, for connection strings, `libpq_uri_regress`, so both of those are rewritten in Jai on top of our client (`stdlib/Extensions/Postgres/tests/conformance/`) and put first on `PATH`. The suites then run unchanged against PostgreSQL's own server, `initdb`, `pg_ctl` and `pg_regress`.

The comparison is between two runs, one with the real `psql` and one with ours, and only tests that pass with the real one count. A difference is a bug in the client or in our `psql`. The `pg-conformance` workflow does this on PostgreSQL 15 to 18 and on the next major while it is in beta, where a failure is reported without failing the run. A push that edits the module tests the newest version only.

```sh
python3 tools/conformance/pg/run.py --jaic target/debug/jaic --pg-config /usr/lib/postgresql/17/bin/pg_config
```

This fetches the sources of the installed server's version and needs its server development headers. `--only` picks tests by name, `--tap` runs the TAP suites, `--pipeline-traces` compares pipeline messages, and `--port` uses a server that is already running.

| Suite | Covers |
| --- | --- |
| Regression | the text form of every built-in type, error fields and positions, notices, `COPY`, `LISTEN`/`NOTIFY`, transactions, big results |
| Binary round trip | every decoded column fetched as text and as binary, compared, and sent back to the server |
| Authentication TAP | SCRAM, MD5, cleartext, `require_auth`, SASLprep, peer, login triggers |
| SSL TAP | `sslmode`, root and client certificates, host names, CRLs, channel binding |
| libpq TAP | URI and key/value parsing, multiple hosts, `target_session_attrs` |
| psql TAP | options, `\watch`, notifications, query cancellation |
| Pipeline traces | the exact messages of nine pipeline scenarios |

pgbench and the isolation tester link libpq, so they can't run, and the [load test](#load-test) stands in for pgbench. GSS, SSPI, tab completion, libpq's C API tests, DNS load balancing and replication are left out. Every skipped test is listed with its reason, in `TAP_SKIPS` and `TAP_BASIC_SKIPS` in `run.py` and in `regress-skip.txt`.

## Our psql

`psql.jai` is the non-interactive half of psql, following the newest release, with `\d` and its relatives following the server's version. The line editor, `\e`, `\password` and `\prompt` are missing. `scan.jai` holds its lexer, `print.jai` the output formats, `describe.jai` the catalog queries behind `\d`, and `psql.jai` options, variables, `\if`, `\g`, `\copy`, pipeline commands and error layout.

## The binary round trip

For each distinct value in each column the client can decode, `roundtrip.jai` fetches it as text and as binary and checks that both decode to the same value, floats bit for bit. It then sends the value back as a parameter and has the server confirm that `$1::T is not distinct from $2::T` and that the two print alike. JSON documents are also decoded and written back.

Types the client doesn't decode (ranges, `inet`, `bit`, arrays of more than one dimension) are counted as skipped. The columns come from the database the regression tests leave behind, plus `edge_values.sql`, which adds the awkward ones: the limits of integers and floats, `NaN`, huge numerics, dates BC, infinities, every `bytea` byte, arrays with nulls and lower bounds, and odd JSON.

## Load test

`benches/tpcb.jai` runs pgbench's TPC-B transaction on eight fibers sharing a `Pool`:

```sh
jacket bench --path stdlib/Extensions/Postgres
jacket bench --path stdlib/Extensions/Postgres tpcb_prepared
```

It starts a [managed server](managed.md), so it needs no `DATABASE_URL`, creates the four `pgbench_` tables at scale 1 and runs `vacuum analyze`. An iteration is one transaction on each of the eight connections, sent as pgbench does, one extended-protocol statement at a time. `tpcb_prepared` uses the statement cache and `tpcb_simple` unnamed statements, and any error fails the case.

At scale 1 there is a single branch row and every transaction updates it, so what is measured is how quickly a lock is handed on, on a scheduler with one thread. The server and its data go in the `target` folder beside the standard library, and `JACKET_OUTPUT_DIR` moves them.
