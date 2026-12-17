# PostgreSQL

`Extensions/Postgres` is a PostgreSQL client with SQL checked while your program compiles. Read the pages in this order.

1. [Overview](design.md): the four layers and when to use each.
2. [Typed queries](typed-queries.md): `Pg.query` and friends check raw SQL against a real database at compile time.
3. [The ORM and COPY](orm.md): `Pg.select`, `insert`, `update` and `delete` with filters written as Jai expressions.
4. [Schema generation](schema.md): turn your migrations into Jai structs for the ORM.
5. [Migrations](migrations.md): forward-only SQL files embedded in the program.
6. [A managed server](managed.md): a private, throwaway PostgreSQL for development and tests.
7. [Conformance and load tests](conformance.md): how the client is checked against PostgreSQL's own suites.

The connection, authentication and the lower-level API are in the [`Postgres` module page](../extensions/postgres.md).
