# Changing Postgres conformance and load test

Notes for changing the code behind [Postgres conformance and load test](../../../postgres/conformance.md).

## Making a change

- **Versions and skips:** `VERSIONS` in `fetch.py`, the workflow matrix in `.github/workflows/pg-conformance.yml` (a beta major is reported but allowed to fail), and `regress-skip.txt`.
- **A new suite:** pin its source in `tools/pg_conformance/fetch.py` and add a step to `run.py`. TAP files go in `TAP_SUITES`, or in `TAP_SKIPS` with a reason.
- **A failing regression file:** run `PYTHONPATH=tools python3 tools/pg_conformance/run.py --only <name>`. `--port <n>` uses a running server and `--shim-only` reuses the last real-psql results. Outputs and diffs land in `target/pg-conformance/run/<major>/`. Fix the client or the shim, never `expected/`.
- **A failing round-trip value:** `tools/pg_conformance/roundtrip.py` prints table, column, original text and what came back. New awkward values are rows in `edge_values.sql`. A new decoded type is a `case` in `check_oid`.
- **Pipeline traces:** `run.py --pipeline-traces` prints the first differing line of each trace.
- **TAP only:** `run.py --tap`, with `--only <path part>` and `--shim-only`.
- **SASLprep data:** `tools/pg_conformance/gen_saslprep.py` regenerates `saslprep_data.jai`.
- **A new PostgreSQL version:** add it to `VERSIONS` in `fetch.py` with the tarball SHA-256, and to the workflow matrix.
- **The load test:** keep the `statements` table in `run_transaction` in step with pgbench's `tpcb-like` script, and keep server and table initialization before the `for b` loop.

## What it relies on

- PostgreSQL source tarballs from `ftp.postgresql.org`. Nothing is vendored. `tests/conformance/COPYRIGHT.postgresql` carries the notice for the catalog queries the shim reuses.
- A server install with `pg_regress` and server headers.
- A C compiler for the helpers, and a valid locale.
- Perl with `IPC::Run` and `Test::More` for the TAP suites.
