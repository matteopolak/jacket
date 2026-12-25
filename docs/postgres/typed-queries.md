# Typed queries

`Extensions/Postgres` lets you write SQL as a string and has it checked while your program compiles. The compiler hands each statement to a real PostgreSQL server, which parses it and reports the type of every parameter and column, so a misspelled column or an argument of the wrong type stops the build, and the rows come back as a struct with a field per column.

The examples on this page come from [a small lending library](../examples/postgres/library) with three tables, `members`, `books` and `loans`, created by the SQL files in its `db/migrations`.

## The database you compile against

Give the compiler a server in `DATABASE_URL`, or in `JACKET_DATABASE_URL` if `DATABASE_URL` already means something else to you. `JACKET_DATABASE_URL` wins when both are set. When the environment has neither, the same two names are read from a `.env` file in the project root, which is the nearest folder above the source file that has a `jacket.toml` or a `db` folder.

If the project has [migrations](migrations.md), queries aren't checked against the tables that happen to be in the database you named. Jacket builds a database of its own from the files in `db/migrations`, called `jacket_` and a hash, and checks against that, so the result is the same on your machine and your colleague's however far either development database has drifted. The role in the URL needs `CREATEDB` for this. A migration you're still editing doesn't cost a database each time: until the files have been unchanged for two seconds, the newer ones run on top of the last database built, inside a transaction that's rolled back, and only the three newest databases are kept. Without migrations the database in the URL is used as it is, and with no server at all you can have Jacket run a [private one](managed.md).

## A first query

```jai fragment program=../examples/postgres/library/queries.jai
list_books :: (db: *Pg.Connection, author: string) {
    rows, error := Pg.query(db, "select title, subtitle from books where author like %author");
    defer Pg.free(*rows);

    if error.kind != .NONE {
        print("%\n", Pg.error_text(error));
        return;
    }

    for rows {
        print("%", it.title);
        if !it.subtitle.null print(": %", it.subtitle.value);
        print("\n");
    }
}
```

`%author` is a variable from the surrounding scope. The compiler parses it as Jai, with its position inside the string, and turns the call into the positional form before anything else sees it, so an editor can rename it or jump to its declaration. A hole can also be `%loan.id`, `%ids[0]` or any expression in `%(...)`. If you'd rather pass values after the string, write a bare `%` for each, though a single call can't mix the two styles. `%%` is a literal percent sign, a `%` followed by a space is left alone, and nothing inside a quoted string or a comment counts, so `like '%@example.com'` needs no escaping. PostgreSQL's own `$1` is rejected.

`rows` owns what the server sent, and the strings in each row point into it until you free it. Two names need care with a namespaced import like the one here. `for rows` finds its iterator only after `using,only(for_expansion) Pg;`, a plain `using Pg;` also bringing in names such as `json` that clash with other modules, and `free` has to be written `Pg.free`, since `Basic` has a `free` that accepts any pointer and would be picked instead.

Columns become fields under their own names, with `s32` for `int4`, `s64` for `int8`, `[] u8` for `bytea`, `[]` of the element type for arrays, and `Pg.Sql_Date`, `Pg.Timestamp`, `Pg.Sql_Interval`, `Pg.Numeric` and `Pg.Sql_Uuid` for the types Jai has nothing for. Text, enums and anything else not listed arrive as strings.

## When a query is wrong

Misspell `subtitle` and the build stops with the server's own complaint, placed inside your string:

```text
queries.jai:40:33: error[call-mismatch]: in call to `query`: 42703: column "subtitel" does not exist
  hint: Perhaps you meant to reference the column "books.subtitle".
```

Arguments are compared with the parameter types the server reported. An integer has to fit, so an `s64` variable is refused for an `integer` column, although a literal is accepted for any integer type, and passing text for a `bigint` gets you `argument 1 is string, but parameter $1 is bigint`. A count that doesn't match the number of `%` is an error too, as is a migration that fails, which is reported at its line in the `.sql` file.

## One row, one value, no rows

```jai fragment program=../examples/postgres/library/queries.jai
lend :: (db: *Pg.Connection, book: s64, member: s64) {
    due := Pg.date_from_civil(2027, 1, 15);
    loan, error := Pg.query_one(
        db,
        "insert into loans (book_id, member_id, due) values (%book, %member, %due) returning id",
    );
    assert(error.kind == .NONE, "%", Pg.error_text(error));
    print("loan % created\n", loan.id);
}
```

`query_one` wants exactly one row, giving a `.NOT_FOUND` error for none and `.USAGE` for more than one. `query_opt` returns the row, a `bool` saying whether there was one, and the error. `query_scalar` is `query_one` for the first column alone, and `execute` returns the number of rows the statement changed. A statement that returns no columns belongs in `execute`, and `query` refuses to compile it. The row from `query_one` and `query_opt` lives in temporary storage, so copy what has to outlive the next reset.

Every one of these takes either a `*Pg.Connection` or a [`*Pg.Pool`](../extensions/postgres.md).

## Nulls

A server describing a statement doesn't say whether a result column can be null, so Jacket works it out. A table column is non-null when it's declared `not null` and nothing on the way to the result can leave it out: the query plan shows whether it passes the optional side of an outer join, in a CTE or subquery as well, or a `rollup`, `cube` or `grouping sets` that doesn't always group by it. A computed column is assumed nullable unless it is a `count`, `exists`, `row_number`, `rank`, `dense_rank`, an `is null` test, a literal, or a `coalesce` whose last argument can't be null.

```jai fragment program=../examples/postgres/library/queries.jai
    rows, error := Pg.query(db, #string SQL
        select b.title, m.name as borrower, l.due
          from books b
          left join loans l on l.book_id = b.id and l.returned is null
          left join members m on m.id = l.member_id
         order by b.id
SQL);
```

`members.name` and `loans.due` are both `not null` in the schema, but a book nobody has borrowed has neither, so `borrower` and `due` are `Pg.Nullable`, with a `value` and a `null` flag, and `Pg.or_else(it.borrower, "nobody")` supplies a default. When you know better than the rules, say so in the alias: `as "total!"` is never null, `as "name?"` may be, and `as "at: Pg.Local_Timestamp"` sets the Jai type, which has to be a built-in type or one of `Pg`'s.

## Table structs

A query whose columns are exactly those of one table, such as `select *` or `returning *`, returns that table's struct from [`db/schema.jai`](schema.md) when the file is loaded where you make the call. Otherwise it gets an anonymous row like any other query. This is what lets a result go straight into a procedure that takes a `Book`:

```jai fragment program=../examples/postgres/library/queries.jai
// `select *` returns the table's struct from db/schema.jai.
show_book :: (db: *Pg.Connection, id: s64) {
    book, found, error := Pg.query_opt(db, "select * from books where id = %id");
    assert(error.kind == .NONE, "%", Pg.error_text(error));

    if found describe(book);
}
```

## Your own row types, and JSON

A `json` or `jsonb` column arrives as `Pg.Json_Raw`, its text, unless something says what's in it. For the table structs that is [`Json_Columns`](schema.md#json-columns). For a single query, declare the row yourself and give the field a `Pg.Sql_Json(T)`, then call `query_as`, which matches columns to fields by name and requires `Nullable` wherever the column can be null:

```jai fragment program=../examples/postgres/library/queries.jai
Tagged :: struct {
    title: string;
    details: Pg.Nullable(Pg.Sql_Json(Book_Tags));
}

Book_Tags :: struct {
    tags: [] string;
}

show_tags :: (db: *Pg.Connection) {
    rows, error := Pg.query_as(Tagged, db, "select title, details from books order by id");
```

The stored documents have a `pages` key too, which `Book_Tags` leaves out. Whether that's acceptable is up to `Pg.Json_Options`, with settings for unknown fields, missing fields and duplicate keys. You can set them on the connection (`Config.json_options`), on the column's type (`Sql_Json(T, OPTIONS)`) or on one call (`json = .{ unknown_fields = .DENY }`), each overriding the one before where it says something, and a struct's own `@json` notes override all three.

## Running it

The program ties these together with a connection and `Pg.migrate`, so against an empty database it creates the tables and some sample rows first:

```console cwd=../examples/postgres/library cache
$ jacket run
❯ library  x86_64-unknown-linux-gnu · jaic 0.47.0
  front end                391 ms   59%
  compile-time code         58 ms    9%
  prepare output            29 ms    4%
  codegen                  121 ms   18%  direct · 4 threads
  link                      33 ms    5%  lld 23.1.8 via cc 13.3.0
  unaccounted               35 ms    5%
  output                 target/out/host/debug/queries
✓ built debug [unoptimized] in 0.67 s
  running    target/out/host/debug/queries
The Dispossessed: An Ambiguous Utopia
loan 2 created
Kindred is on the shelf
The Dispossessed is with Ada until 2026-11-30
Piranesi is with Grace until 2027-01-15
The Dispossessed (hardback), 387 pages
Kindred: ["time travel"]
The Dispossessed: ["anarchism"]
31 bytes of titles
3 books, 2 members renamed
2 loans extended, the last is due 2027-01-22
```

## Large results

`query` holds the whole result in memory. `stream` asks for `batch` rows at a time (1000 unless you say otherwise) and decodes them one by one as the loop reaches them:

```jai fragment program=../examples/postgres/library/queries.jai
    total := 0;
    error: Pg.Pg_Error;
    for Pg.stream(db, *error, "select title from books", batch = 100) total += it.title.count;
    assert(error.kind == .NONE, "%", Pg.error_text(error));
```

A string in `it` is only good until the next batch arrives, the connection is busy until the loop ends, and `break` cancels the statement. It takes a connection, not a pool.

## Several statements in one round trip

A pipeline sends statements without waiting for each answer. `queue` and `queue_execute` are checked like `query` and `execute` and hand back a `Pending`, which `take` turns into the result:

```jai fragment program=../examples/postgres/library/queries.jai
    pipeline := Pg.begin_pipeline(db);
    defer Pg.end_pipeline(pipeline);

    books := Pg.queue(pipeline, "select count(*) as n from books");
    renamed := Pg.queue_execute(pipeline, "update members set name = upper(name)");

    counted, count_error := Pg.take(pipeline, books);
    defer Pg.free(*counted);
    changed, change_error := Pg.take(pipeline, renamed);
```

The statements up to a sync run as one implicit transaction, so after one fails, the rest report `.ABORTED`.

## Dates and times

`Pg.days`, `hours`, `minutes` and `seconds` build a `Pg.Sql_Interval` that you can add to or subtract from a `Pg.Timestamp`, or pass as a parameter. A day is a calendar day and the other units are exact. The Jai operators work in UTC, whereas `now() - interval '7 days'` in SQL uses the session's time zone. With a namespaced import they're written `Pg.operator +(t, Pg.days(1))`, or `using Pg;` brings them into scope. `date_from_civil` and `civil_from_date` convert between a `Sql_Date` and a year, month and day.

## Building without a database

Each description is saved as a JSON file in `db/queries`, named after a hash of the statement. Commit these, and a fresh checkout or a CI job builds with no server:

```console cwd=../examples/postgres/library
$ jacket check
❯ library  x86_64-unknown-linux-gnu · jaic 0.47.0
  front end                350 ms   86%
  compile-time code         59 ms   14%
✓ checked in 0.41 s
```

An entry stays good while the migrations are unchanged. When they have changed, Jacket asks the server whether the tables, views, types and functions the statement uses still look the same, and describes it again if not. With no server to ask, an entry made under other migrations is out of date. With `JACKET_PG_OFFLINE=1` it never connects, and a missing or outdated entry is a compile error.

The pg tool keeps the folder honest. `prepare` describes every entry again and rewrites those that changed, while `check` changes nothing and fails on an entry that differs:

```sh
tool="$(jaic -print_stdlib)/Extensions/Postgres/Tool/main.jai"
jaic "$tool" -interp -- prepare --build "jacket check" --prune
jaic "$tool" -interp -- check --build "jacket check"
```

`--build` runs your build first, with `JACKET_PG_CHECK` set so that it records which queries it compiled, in `db/queries/used.txt` (there's no need to commit that file). With that list, `check` also fails on entries no query uses and queries that have no entry (without it, it says that it didn't look), and `--prune` lets `prepare` delete the unused ones. The same tool generates the schema file and runs migrations ([schema generation](schema.md)).

## Settings

| Variable | What it sets |
| --- | --- |
| `JACKET_DATABASE_URL`, `DATABASE_URL` | the server that queries are described with |
| `JACKET_PG_MANAGED=1` | the use of a [managed server](managed.md) when there is no URL, as `[postgres] managed = true` in `jacket.toml` does |
| `JACKET_PG_MANAGED_VERSION`, `JACKET_PG_MANAGED_CACHE` | the release the managed server runs, and where it's kept |
| `JACKET_PG_OFFLINE=1` | building without ever connecting |
| `JACKET_PG_SEARCH_PATH` | the `search_path` that queries are described under |
| `JACKET_PG_ROOT` | the project root, in place of the one found from the source file |
| `JACKET_PG_CHECK` | the recording of the queries a build compiles |
| `JACKET_PG_BUILD_DELAY_MS` | how many milliseconds migrations must be unchanged before a database is built from them (2000) |

Folder names and the oldest server you support are module parameters:

```jai fragment
Pg :: #import "Extensions/Postgres"(MIGRATIONS = "db/migrations", SCHEMA = "db/schema.jai", QUERY_CACHE = "db/queries", MIN_SERVER_VERSION = 15);
```

A describe against a server older than `MIN_SERVER_VERSION` fails. A build answered from the cache talks to no server, so nothing is checked then.

## At run time

The SQL has to be a constant, since it is read while compiling; `query_dynamic` takes a string you build yourself and checks nothing. A typed query runs as a named statement that each connection parses once and afterwards only binds, and arguments are encoded according to their static types. `plan = .CUSTOM` uses the unnamed statement instead, for a query whose best plan depends on the values.
