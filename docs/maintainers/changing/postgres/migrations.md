# Changing Postgres migrations

Notes for changing the code behind [Postgres migrations](../../../postgres/migrations.md).

## Making a change

- New bookkeeping columns go in the `create table` inside `migration_status`. Existing databases already have the table, so add an `alter table ... add column if not exists` next to it.
- `split_statements` only needs statement ends. The psql shim in `tests/conformance/scan.jai` has the full lexer.

## What it relies on

`File_Utilities.file_list`, `Extensions/Digest`, and the client's `execute_script` and `query_dynamic`. Tests are in `tests/migrate.jai`, with fixtures in `tests/migrations*/`. Most need `JAI_PG_TEST_PORT`.
