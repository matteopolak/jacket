# The Postgres client and its layers

`Extensions/Postgres` is a PostgreSQL client written in Jai that checks your SQL while the program compiles. It comes in four layers, and each works without the ones above it.

1. The [client](../extensions/postgres.md) speaks the wire protocol on [`Io`](../extensions/io-engine.md) fibers and [`Tls`](../extensions/tls.md): authentication, the extended protocol, pipelines, `COPY`, `LISTEN`/`NOTIFY`, cancellation and a pool.
2. [Typed queries](typed-queries.md) have a real server describe each statement during the build, so row types, argument types and nullability come from the database.
3. [Migrations](migrations.md) are SQL files that say what the database looks like, and [schema generation](schema.md) turns them into Jai structs that you commit.
4. The [ORM](orm.md) writes `select`, `insert`, `update` and `delete` from filters that are Jai expressions, and compiles them down to typed queries.

A typed query with a variable in it looks like this:

```jai fragment program=../examples/postgres/library/queries.jai
// `select *` returns the table's struct from db/schema.jai.
show_book :: (db: *Pg.Connection, id: s64) {
    book, found, error := Pg.query_opt(db, "select * from books where id = %id");
    assert(error.kind == .NONE, "%", Pg.error_text(error));

    if found describe(book);
}
```

`%id` names the parameter `id`. There's nothing special about Postgres here: the string parameter is marked `@Interpolates("sql")`, and for any such parameter the compiler parses the [holes in the string](../spec/types/strings.md) as expressions in the caller's scope and rewrites the call to positional form. That is why type errors point into the string, and why hover, go to definition and rename work on the names in it.

## Where descriptions come from

The code that asks a server to describe a statement is the same client that runs in your program, since compile-time code has full access to the machine. It asks the server in `DATABASE_URL`, or a [managed](managed.md) private one, and saves each answer in `db/queries`, so CI and offline builds need no server at all.

An editor gets the same answers from a `jaic -interp` process that stays running, which only a [trusted workspace](../editors/workspace-trust.md) starts. Other `#run` code stays sandboxed in the editor.
