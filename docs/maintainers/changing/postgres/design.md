# Changing Postgres client and compile-time ORM

Notes for changing the code behind [Postgres client and compile-time ORM](../../../postgres/design.md).

## Making a change

- A column has one Jai type everywhere (typed queries, `generate`, `copy`). Change `jai_type_of` once.
- Tests that need a server read `JAI_PG_TEST_PORT`. The PostgreSQL suites are in [conformance](../../../postgres/conformance.md).

## What it relies on

[Io](../../../extensions/io-engine.md), [Tls](../../../extensions/tls.md), [Json](../../../extensions/json.md), SHA-256, HMAC and PBKDF2 from [Digest](../../../extensions/digest.md), and the compile-time `Service` worker for the editor.
