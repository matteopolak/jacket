# Postgres migrations

`Extensions/Postgres` runs forward-only SQL migrations. The files are embedded in the program at compile time, so production needs nothing on disk. `Pg.migrate` applies them at startup.

```jai
MIGRATIONS :: #run Pg.load_migrations("db/migrations");   // relative to this file

applied, error := Pg.migrate(db, MIGRATIONS);
```

## Writing migrations

Put each migration in `db/migrations/NNNN_name.sql`. The number is the version and must be unique.

A first line of `-- jacket: no-transaction` runs the file outside a transaction. The file is split into statements (`split_statements`) and they are sent one by one. If one fails half way, the earlier ones stay applied, so write them to be repeatable (`if not exists`).

`load_migrations` lists the folder, parses the names, hashes each file with SHA-256 and sorts by version. A bad name or a repeated version is a compile error at the `#run`.

## Applying migrations

`migrate` takes an advisory lock, creates `jacket_migrations` if it is missing, and compares your list with the table. Each migration gets one of these statuses (`migration_status`): `PENDING`, `APPLIED`, `MODIFIED`, `MISSING` or `OUT_OF_ORDER`.

- It applies nothing and refuses on `MODIFIED` or `MISSING`, unless `allow_modified` is set.
- It refuses on `OUT_OF_ORDER`, unless `allow_out_of_order` is set.
- Each pending file runs in its own transaction and is recorded in it.
- A failure rolls back that migration only. The error starts `migration <name> failed:`.

`Migrate_Options` has `allow_modified` and `allow_out_of_order`, both false by default. The table name is fixed (`MIGRATIONS_TABLE`).

## Schema hash

`schema_hash` chains SHA-256 over each migration's name and digest. Any rename, edit, add or remove changes it. The describe service and the `db/schema.jai` check key on it.

## What it relies on

`File_Utilities.file_list`, `internal/crypto/sha`, and the client's `execute_script` and `query_dynamic`. Tests are in `tests/migrate.jai`, with fixtures in `tests/migrations*/`. Most need `JAI_PG_TEST_PORT`.

## Changing it

- New bookkeeping columns go in the `create table` inside `migration_status`. Existing databases already have the table, so add an `alter table ... add column if not exists` next to it.
- `split_statements` only needs statement ends. The psql shim in `tests/conformance/scan.jai` has the full lexer.
