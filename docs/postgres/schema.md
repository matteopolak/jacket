# Schema generation

`generate` turns the project's [migrations](migrations.md) into `db/schema.jai`, a Jai file with a struct for every table and view and an enum for every Postgres enum. You commit it next to the SQL, which stays the source of truth, and it is what the [ORM](orm.md) works on and what a `select *` typed query returns. The command is part of the pg tool, which is run with `jaic`:

```sh
tool="$(jaic -print_stdlib)/Extensions/Postgres/Tool/main.jai"
jaic "$tool" -interp -- generate
```

It finds the project from the folder you run it in, or takes `--root DIR`, and `--out FILE` writes somewhere other than `db/schema.jai`. The database named by `DATABASE_URL` is only where it gets a server: the tables are read from the database Jacket [builds from your migrations](typed-queries.md#the-database-you-compile-against), so a column you added by hand in development doesn't end up in the file.

## What it writes

The library project used in these pages has this table in its first migration:

```sql
create table books (
    id bigint generated always as identity primary key,
    title text not null,
    author text not null,
    format format not null default 'paperback',
    subtitle text,
    details jsonb
);
```

It comes out as:

```jai program=../examples/postgres/library/db/schema.jai
/// Table public.books.
Book :: struct @PgTable("public.books") @PgHasMany("loans", "Loan", columns("book_id"), references("id")) {
    /// bigint, not null
    id: s64; @PgPrimaryKey @PgDefault @PgGenerated
    /// text, not null
    title: string;
    /// text, not null
    author: string;
    /// format, not null
    format: Format; @PgDefault
    /// text, nullable
    subtitle: Pg.Nullable(string);
    /// jsonb, nullable
    details: Pg.Nullable(Pg.Sql_Json(Pg.json_column_type("books.details"), Pg.json_column_options("books.details")));
}
```

The notes carry what the types can't, and the ORM reads them. `@PgTable` names the table. A foreign key puts `@PgBelongsTo("name", "Target", columns("author_id"), references("id"))` on the table that has it and `@PgHasMany("name", "Source", columns("author_id"), references("id"))` on the table it points to. In both, `columns` are on the referring table and `references` on the one referred to. The first relation is named after the key column without its `_id`, the second after the referring table. On a column, `@PgPrimaryKey` marks the key, `@PgDefault` means an insert may leave it out, `@PgGenerated` means an insert may not set it, and `@PgJson` marks a `json` column as opposed to `jsonb`.

A struct is named after its table in `Pascal_Case` and the singular, so `blog_posts` becomes `Blog_Post`, and a table outside `public` has its schema in front, as in `Audit_Event` for `audit.events`. If two tables would get the same name, the later one keeps its plural or gets `_Table` or `_View` on the end. Views, materialized views, partitioned tables and foreign tables get structs too, with every column of a view `Nullable`, since Postgres doesn't say which of them can be null. A column whose name is a word Jai reserves, such as `using` or `context`, can't be a field, and `generate` says which one to rename in a migration.

An enum label that works as a Jai name is used as it is, so `'paperback'` is `.paperback`. One that doesn't, because of a space, a leading digit or the like, is spelled with `__` in front and the odd bytes in hex, which makes `'in progress'` into `__in_20progress`. `Pg.enum_label` and `Pg.enum_member_name` convert between the two.

## When the file is out of date

The header records a hash of the migrations, and the file checks it while your program compiles, with `#run Pg.check_schema(#file)`. Once a migration is added, edited, renamed or removed, the build stops with `db/schema.jai is stale: run the pg tool's generate`. The check only reads the files in `db/migrations`, so it needs no server.

## JSON columns

A `json` or `jsonb` column is a `Pg.Sql_Json` whose Jai type isn't written in the generated file. It comes from a list you keep yourself in `db/json_columns.jai`, which `schema.jai` loads when it exists:

```jai program=../examples/postgres/library/db/json_columns.jai
Book_Details :: struct {
    pages: int;
    tags: [] string;
}

Json_Columns :: Pg.Json_Column.[
    .{ column = "books.details", type = Book_Details },
];
```

`column` is `table.column`, with the schema first outside `public`. A third member, `options`, takes [`Pg.Json_Options`](../extensions/json.md) for that column, to reject unknown fields for instance. A column that isn't listed holds `Pg.Json_Raw`, the document's text, and listing something that isn't a JSON column is a compile error. Because the file only refers to the list, changing it needs no `generate`.

## Proposing a migration from structs

If you would rather design a change as structs, edit `db/schema.jai` and run `diff`, which compares your structs with what the migrations build and writes the next migration from the difference. Here `Book` was given an `isbn: Pg.Nullable(string)` field, `Member` an `email: string`, and the file a new struct:

```jai fragment
Shelf :: struct @PgTable("public.shelves") {
    id: s64; @PgPrimaryKey
    label: string;
}
```

```sh
jaic "$tool" -interp -- diff --name "add shelves"
```

This writes `db/migrations/0003_add_shelves.sql`:

```sql
-- Proposed by the pg tool's `diff` from the structs in db/schema.jai. It is a starting point:
-- review it, edit it, and resolve every TODO before running `migrate`.

create table "public"."shelves" (
    "id" bigint not null,
    "label" text not null,
    primary key ("id")
);

alter table "public"."books" add column "isbn" text;
alter table "public"."members" add column "email" text not null;

-- TODO: "public"."members"."email": not null with no default fails on a table that has rows; add a default or fill it in first
```

Nothing is applied. You read the file, deal with its `TODO`s, run [`migrate`](migrations.md) and then `generate`, which replaces your edits with the file as the database now has it. Without `--name` the migration is called `schema_changes`, and when nothing differs no file is written.

`diff` proposes new tables, columns, enums, enum values and schemas, and drops `not null` from a field that became `Nullable`. What it can't decide, or what could lose data, is left as a comment: a removed field or table (with the `drop` commented out), what may be a rename, a changed type, adding `not null`, a removed enum label, and `@PgDefault` or `@PgGenerated` on a new column, whose expression only you know. It doesn't compare primary keys, or relation notes on tables that already exist.

It reads the schema file as text, so it works while the file doesn't compile. That also means it expects the layout `generate` writes, with one field to a line and no default values, and it names the line that departs from it.

## Settings

The server comes from `JACKET_DATABASE_URL`, `DATABASE_URL` or the project's `.env`, the same [settings](typed-queries.md#settings) typed queries use, and the role needs `CREATEDB` to build the schema database. `generate` and `diff` also work with a [managed server](managed.md) instead of a URL.
