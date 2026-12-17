# Changing Postgres typed queries

Notes for changing the code behind [Postgres typed queries](../../../postgres/typed-queries.md).

## Making a change

- **Placeholder syntax:** `sql_scan.jai`. Keep `rewrite_placeholders` and `source_offset_of` in step.
- **Nullability rules:** `describe.jai`.
- **Cache format:** `entry.jai`. Entries record `ENTRY_FORMAT`. Bump it when the description, the `%` rewrite or the alias syntax changes, and old files are described again.
- **Schema database naming and pruning:** `schema_databases.jai`. Statement cache: `statements.jai`.
- **Macros:** `#expand` with `@Interpolates("sql")` in `typed.jai`.
- **Row decoding** (`read_row_code`) and the copy in `fetch_all` (`copy_size_code`, `copy_into_code`) are written per row type at compile time. A new kind of owned member (a string, array or pointer is one) goes in `copy_needed` and both generators.

Gotchas:

- `Rows` buffers the whole result. `fetch_all` copies rows and everything they point to into one block that outlives `free`.
- `query_one`, `query_opt` and `query_scalar` return values in temporary storage.
- Alias type overrides resolve in the module's scope, so user types in `Sql_Json(T)` overrides need `query_as`.
- Unreachable databases are silent in the editor and errors in builds.

## What it relies on

The wire client, `Json`, `Service` and `Io`, and SHA-256. Tests are `tests/typed_scan.jai` (offline) and `tests/typed/run.sh` (needs `JAI_PG_TEST_PORT`).
