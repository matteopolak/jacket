# Postgres conformance and load test

The Postgres client is checked against PostgreSQL's own test suites as well as its own tests. The `pg-conformance` workflow fetches the suites at pinned versions (15 to 18, plus the next major in beta) and runs them against real servers. A `managed` job runs the [managed-server](managed.md) tests on Linux, macOS and Windows.

## What runs

PostgreSQL's suites drive the server through `psql` and, for URI parsing, `libpq_uri_regress`. Both are built here as Jai programs on our client (`tests/conformance/`) and put first on `PATH`. The suites run unchanged. The server, `initdb`, `pg_ctl` and `pg_regress` are PostgreSQL's own.

Runs are differential. Each suite runs once with the real `psql` and once with the shim, and only tests that pass with the real one count. Any difference is a client bug or a shim bug, and both get fixed.

| Suite | Covers |
| --- | --- |
| Regression (`src/test/regress`) | text I/O of every built-in type, error fields and positions, notices, COPY, LISTEN/NOTIFY, transactions, big results |
| Binary round trip (`roundtrip.jai`, `edge_values.sql`) | every decoded column fetched as text and binary, compared, sent back as a parameter and compared on the server; json documents too |
| Authentication TAP | SCRAM, MD5, cleartext, `require_auth`, SASLprep, peer, login triggers |
| SSL TAP | `sslmode`, root certs, host names, client certs, CRLs, channel binding |
| libpq TAP | URI and key/value parsing, multiple hosts, `target_session_attrs` |
| psql TAP | options, `\watch`, notifications, query cancellation |
| Pipeline traces (`pipeline_traces.jai`) | the exact message sequence of nine pipeline scenarios |

Some suites do not apply. pgbench and the isolation tester link libpq, so the [load test](#load-test) stands in for pgbench. Other parts are skipped with a reason: GSS rows, SSPI (Windows), tab completion, libpq's C API tests, DNS load balancing and replication mode. The skip lists are `TAP_SKIPS` and `TAP_BASIC_SKIPS` in `run.py`, and `tests/conformance/regress-skip.txt`.

### The psql shim

`tests/conformance/psql.jai` is psql's non-interactive half. It follows the newest psql, and `\d` and related commands follow the server's version. The line editor, `\e`, `\password` and `\prompt` are left out. It is made of four files:

- `scan.jai`: psql's lexer.
- `print.jai`: every output format.
- `describe.jai`: the `\d` family, using psql's catalog queries.
- `psql.jai`: options, variables, `\if`, `\g*`, `\copy`, pipeline commands and the error layout.

### The binary round trip

For each distinct value of each column the client decodes, the check does three things:

1. Fetches the value as text and as binary, and checks both decode to the same value (floats by bit pattern).
2. Sends the value back as a parameter.
3. Has the server check `$1::T is not distinct from $2::T` and that the text is the same.

Types the client does not decode (ranges, `inet`, `bit`, multi-dimensional arrays) are counted as skipped. `edge_values.sql` adds awkward values: integer and float limits, `NaN`, huge numerics, BC dates, infinities, every `bytea` byte, arrays with nulls and lower bounds, and odd json.

## Load test

`stdlib/Extensions/Postgres/benches/tpcb.jai` runs pgbench's TPC-B transaction through eight fibers sharing one `Pool`. Each sample starts a [managed](managed.md) scratch server, loads scale-1 tables and stops the server afterwards.

```sh
jacket bench --path stdlib/Extensions/Postgres
jacket bench --path stdlib/Extensions/Postgres tpcb_prepared
```

Setup creates the four `pgbench_*` tables with pgbench's row counts, then runs `vacuum analyze`. Each iteration runs one transaction on each of eight clients: `begin`, three updates, a select, an insert and `end`, each a separate extended-protocol statement. `tpcb_prepared` uses the statement cache and `tpcb_simple` uses unnamed statements. An error fails the case.

At scale 1 every transaction updates the single branch row, so the run measures lock hand-off on a scheduler with one thread.

`JACKET_OUTPUT_DIR` moves the scratch cluster from its default `target/tpcb-bench`. No `DATABASE_URL` is used.

## What it relies on

- PostgreSQL source tarballs from `ftp.postgresql.org`. Nothing is vendored. `tests/conformance/COPYRIGHT.postgresql` carries the notice for the catalog queries the shim reuses.
- A server install with `pg_regress` and server headers.
- A C compiler for the helpers, and a valid locale.
- Perl with `IPC::Run` and `Test::More` for the TAP suites.

## Changing it

- **Versions and skips:** `VERSIONS` in `fetch.py`, the workflow matrix in `.github/workflows/pg-conformance.yml` (a beta major is reported but allowed to fail), and `regress-skip.txt`.
- **A new suite:** pin its source in `tools/pg_conformance/fetch.py` and add a step to `run.py`. TAP files go in `TAP_SUITES`, or in `TAP_SKIPS` with a reason.
- **A failing regression file:** run `PYTHONPATH=tools python3 tools/pg_conformance/run.py --only <name>`. `--port <n>` uses a running server and `--shim-only` reuses the last real-psql results. Outputs and diffs land in `target/pg-conformance/run/<major>/`. Fix the client or the shim, never `expected/`.
- **A failing round-trip value:** `tools/pg_conformance/roundtrip.py` prints table, column, original text and what came back. New awkward values are rows in `edge_values.sql`. A new decoded type is a `case` in `check_oid`.
- **Pipeline traces:** `run.py --pipeline-traces` prints the first differing line of each trace.
- **TAP only:** `run.py --tap`, with `--only <path part>` and `--shim-only`.
- **SASLprep data:** `tools/pg_conformance/gen_saslprep.py` regenerates `saslprep_data.jai`.
- **A new PostgreSQL version:** add it to `VERSIONS` in `fetch.py` with the tarball SHA-256, and to the workflow matrix.
- **The load test:** keep the `statements` table in `run_transaction` in step with pgbench's `tpcb-like` script, and keep server and table initialization before the `for b` loop.
