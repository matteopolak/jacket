# Migrations

Migrations are SQL files in `db/migrations` that only go forward. `#run Pg.load_migrations` reads them into your program while it compiles, so the server you deploy to needs no files beside the executable, and `Pg.migrate` applies the ones the database hasn't had:

```jai program=../examples/postgres/library/migrate.jai
MIGRATIONS :: #run Pg.load_migrations("db/migrations");
```

```jai program=../examples/postgres/library/migrate.jai
        failure: Pg.Migration_Failure;
        applied, migrate_error := Pg.migrate_reporting(db, MIGRATIONS, *failure);

        if migrate_error.kind != .NONE {
            print("%\n", ifx failure.name then Pg.describe_failure(failure) else Pg.error_text(migrate_error));
            exit(1);
        }

        print("applied % migrations\n", applied);

        status, status_error := Pg.migration_status(db, MIGRATIONS);
        assert(status_error.kind == .NONE, "%", Pg.error_text(status_error));

        for status print("% %\n", it.name, it.state);
```

On an empty database:

```console cwd=../examples/postgres/library cache
$ jacket run migrate.jai
❯ library  x86_64-unknown-linux-gnu · jaic 0.47.0
  front end                225 ms   53%
  compile-time code         20 ms    5%
  prepare output            21 ms    5%
  codegen                   97 ms   23%  cranelift 0.134.4 · 4 threads
  link                      37 ms    9%  lld 23.1.8 via cc 13.3.0
  unaccounted               26 ms    6%
  output                 target/out/host/debug/migrate
✓ built debug [unoptimized] in 0.43 s
  running    target/out/host/debug/migrate
applied 2 migrations
0001_library APPLIED
0002_sample_books APPLIED
```

`Pg.migrate` is the same call without the `failure` argument, for when the error's text is enough. The folder is relative to the file that names it.

## The files

A file is called `NNNN_name.sql`, and the number at the front is its version, which no other file may have. A badly named file or a repeated number stops the compile. `new` in the pg tool creates the next one, numbered after the newest, and `status` and `migrate` do from the command line what the program above does:

```sh
tool="$(jaic -print_stdlib)/Extensions/Postgres/Tool/main.jai"
jaic "$tool" -interp -- new "add shelves"
jaic "$tool" -interp -- status
jaic "$tool" -interp -- migrate
```

`status` and `migrate` work on the database in `DATABASE_URL`, or `JACKET_DATABASE_URL`, itself, unlike [`generate`](schema.md) and [typed queries](typed-queries.md), which build their own from these files.

## Applying them

Give `migrate` a connection that isn't in a transaction. A file that sets `search_path` changes it for that file only. Each pending file runs in its own transaction, together with the row that records it in the `jacket_migrations` table. When a statement fails, that file is rolled back, the ones before it stay applied, and the error says where it stopped:

```text
migration 0003_shelves.sql failed at line 3: relation "boks" does not exist
```

`migrate` holds an advisory lock while it works, so several copies of a server starting at once apply each file once.

Some statements, `create index concurrently` among them, can't run inside a transaction. A file whose first line is `-- jacket: no-transaction` is sent one statement at a time without one, which means that if the third statement fails the first two have happened and the file isn't recorded. Write such a file so that running it again works, with `if not exists` and the like.

## Changed and out of order files

Before applying anything, `migrate` compares the list with the table, and `migration_status` returns the result: every migration is `PENDING`, `APPLIED`, `MODIFIED` (applied, then edited), `MISSING` (applied, and no longer in the list) or `OUT_OF_ORDER` (pending, but numbered below one that's applied, as happens when two branches are merged). The last three are refused:

```text
usage error: migration 0001_library was applied, but its file has changed since; restore it, or migrate with allow_modified
```

`Pg.Migrate_Options` can let them through. `allow_modified` accepts changed and missing files, and `allow_out_of_order` runs the late ones:

```jai fragment
applied, error := Pg.migrate(db, MIGRATIONS, .{ allow_out_of_order = true });
```

A file counts as changed when any byte of it does, line endings included, so a repository that is checked out on Windows wants this in `.gitattributes`:

```text
*.sql text eol=lf
```

The same digests, chained over every file's name and contents, make up the schema hash (`Pg.schema_hash`), which tells [`db/schema.jai`](schema.md#when-the-file-is-out-of-date) and the cached query descriptions that the migrations have moved on.
