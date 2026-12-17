# Changing Postgres ORM

Notes for changing the code behind [Postgres ORM](../../../postgres/orm.md).

## Making a change

- **Pruning:** `orm_read_columns` decides the columns and `orm_each_code` writes the loop.
- **Relations:** `orm_relation` parses the notes, `orm_related_column` writes the subquery, and `orm_load_code` writes `load_many` and `load_one`. The note format is shared with `generate.jai` and `diff.jai`.
- **A new operator or call:** add a case in `orm_binary` or `orm_call`, a stub next to `like`, a use in `tests/orm/main.jai` and an error case in `tests/typed/bad.py`.
- **A new parameter type:** edit `parameter_cast`. An unknown type gets no cast.
- **A new COPY type:** add it to `scalar_oid` and `put_scalar` (`encoders.jai`; query arguments and array elements get it too, once it is in `PLAIN_TYPES`), and to `put_copy_value`, which has its own typed branch per type. A type with no branch there is an error naming it.
- Inside an `#expand` macro, `return f()` of a two-value call crashes the compiler today. The generated code binds results to locals first.
- A `Nullable(T)` zero value is not null.

## What it relies on

`typed.jai` and the describe service, `query.jai` (`run_script`, `Script_Hooks`), `codecs.jai`, `Compiler` (`compiler_get_nodes`, `compiler_report`) and `Program_Print`. Tests: `test_copy_out` in `tests/server.jai`, `test_copy` in `tests/orm/main.jai`, `tests/orm/` (run by step 8 of `tests/typed/run.sh`), and the `orm` cases of `tests/typed/bad.py`.
