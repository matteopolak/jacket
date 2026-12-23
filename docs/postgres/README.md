# PostgreSQL

`Extensions/Postgres` is a PostgreSQL client that checks your SQL while your program compiles. These pages build on each other in this order.

1. [The layers](design.md): what each part does and how they fit together.
2. [Typed queries](typed-queries.md): raw SQL, checked against a real database.
3. [The ORM and COPY](orm.md): queries written with filters that are Jai expressions.
4. [Schema generation](schema.md): Jai structs made from your migrations.
5. [Migrations](migrations.md): forward-only SQL files built into the program.
6. [A managed server](managed.md): a private PostgreSQL for development and tests.
7. [Conformance and load tests](conformance.md): how the client is held to PostgreSQL's own suites.

Connecting, authentication and the lower-level calls are on the [module's page](../extensions/postgres.md).
