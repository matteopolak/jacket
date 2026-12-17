# Changing Postgres schema generation

Notes for changing the code behind [Postgres schema generation](../../../postgres/schema.md).

## Making a change

- **Generator and catalog queries:** `generate.jai`. A new note is printed in `append_relation` and read by the ORM. A new column attribute goes in `Catalog_Column`, `load_relations` and the offline test's catalog.
- **Staleness check, `Json_Column`, enum spelling:** `schema.jai`. A new JSON option goes in `json_options.jai`.
- **Tool commands:** `Tool/main.jai`.
- **`diff`:** the parser and SQL writer are in `diff.jai`. A new Jai type goes in `sql_type_of_text`. A new kind of change goes in `propose_create`, `propose_alter` or `compare_column`, with output in `tests/schema/diff_expected.txt`. Names (`assign_names`) and field text (`field_type`) live in `generate.jai`, so both commands agree.
- **Statement order matters.** A `create table` may use a type created above it, and `alter type ... add value` cannot be used in the transaction that adds it.
- **Golden files** (`tests/schema/offline_expected.txt`, `expected_schema.txt`) change with any output change, so read the diff. Output must stay stable under `jaifmt`.

## What it relies on

The wire client, `migrate`, `read_migrations`, `schema_hash`, `jai_type_of`, `find_project_root`, `schema_databases.jai` and `enum_label`. Tests are `tests/schema.jai` (offline; with `JAI_PG_TEST_PORT` it also uses a real schema database) and `tests/schema/run.sh`.
