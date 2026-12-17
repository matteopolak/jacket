# Postgres client and compile-time ORM

`Extensions/Postgres` is a PostgreSQL client written in Jai. Your SQL is checked while your program compiles. It has four layers, and each one works without the ones above it:

1. **Client.** The wire protocol on [Io](../extensions/io-engine.md) fibers and [Tls](../extensions/tls.md): auth, extended protocol, pipelines, COPY, LISTEN/NOTIFY, cancellation and a pool. Reference: [Postgres client](../extensions/postgres.md).
2. **Typed queries.** A real server describes `Pg.query(db, "select ... where id = %id")` at compile time, so row types, nullability and argument types come from the database. See [typed queries](typed-queries.md).
3. **Schema and migrations.** SQL migrations are the source of truth. Jai structs are generated from them and committed. See [migrations](migrations.md) and [schema and diff](schema.md).
4. **ORM.** `Pg.select`, `insert`, `update` and `delete` take filters as Jai expressions and lower to layer 2. See [orm.md](orm.md).

```jai
rows, error := Pg.query(db, "select id, email from users where id = %user_id");
for rows print("% <%>\n", it.id, it.email);
```

## Inline parameters

Inside the SQL string, these are arguments:

- `%name`
- `%name.field`
- `%array[i]`
- `%(any expression)`

`%%` is a literal `%`. Quoted strings, quoted identifiers and comments are skipped, so `like '%@example.com'` needs no escape. A `%` followed by a space is plain, so `a % b` is modulo.

The compiler's `@Interpolates("sql")` note does this, not Postgres code. The compiler parses each hole as an expression in the caller's scope, with spans pointing into the string, and rewrites the call to positional form. Type errors, hover, go to definition and rename then work on names inside the string. See [inline holes](../language/strings.md).

## Nullability

A describe says nothing about nulls, so the macro works them out:

- A table column is non-null if `attnotnull` is set and it is not on the nullable side of an outer join. The generic `EXPLAIN` plan shows which side that is.
- Computed columns are nullable unless they are `count(...)`, a literal, an `exists(...)`, or a `coalesce` ending in a non-null.
- Aliases override: `as "posts!"` forces non-null, `as "name?"` forces nullable, and `as "at: Pg.Local_Timestamp"` sets the Jai type.
- Nullable values are `Nullable(T)` with `value` and `null`, and `or_else(x, default)`.

## Compile-time description

- The client that runs in your program is the same one macros use to describe statements. Compile-time code has full host access, so there is no second implementation.
- Describe requests go to the server you name (`DATABASE_URL`) or to a [managed](managed.md) private one. Answers are cached in `db/queries`, so CI and offline builds need no server.
- The editor gets the same answers from a long-lived `jaic -interp` worker that a trusted workspace starts ([workspace trust](../tools/workspace-trust.md)). Ordinary `#run` code in the editor stays sandboxed.

## What it relies on

[Io](../extensions/io-engine.md), [Tls](../extensions/tls.md), [Json](../extensions/json.md), SHA-256, HMAC and PBKDF2 from [Digest](../extensions/digest.md), and the compile-time `Service` worker for the editor.

## Changing it

- A column has one Jai type everywhere (typed queries, `generate`, `copy`). Change `jai_type_of` once.
- Tests that need a server read `JAI_PG_TEST_PORT`. The PostgreSQL suites are in [conformance](conformance.md).
