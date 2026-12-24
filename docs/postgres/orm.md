# The ORM and COPY

`Pg.select`, `insert`, `update` and `delete` work on the structs that [schema generation](schema.md) writes to `db/schema.jai`, with filters written as Jai expressions. The expressions become SQL while the program builds and then go the way of any [typed query](typed-queries.md), described by the database, checked and cached, so no SQL is put together at run time.

The examples use the same [lending library](../examples/postgres/library), with its `Book`, `Member` and `Loan` structs.

## Changing rows

```jai fragment program=../examples/postgres/library/orm.jai
    due := Pg.date_from_civil(2027, 1, 15);
    loan, error := Pg.insert(db, Loan.{ book_id = 3, member_id = 2, due = due });
    assert(error.kind == .NONE, "%", Pg.error_text(error));

    moved, update_error := Pg.update(db, Loan, set = #code it.due = it.due + 14, where = #code it.id == loan.id);
    removed, delete_error := Pg.delete(db, Member, where = #code it.name == "Nobody");
```

`insert` returns the row as the table now holds it, including what the database filled in: fields the schema marks as having a default or being generated, such as `id` here, are never sent. `insert_many` does the same for an array, one statement per row. `update` and `delete` return the number of rows they changed, and both require `where`, so that changing a whole table has to be asked for with `where = #code true`. `set` can also be a block of several assignments.

## Filters

```jai fragment program=../examples/postgres/library/orm.jai
    wanted := "%the%";
    books, error := Pg.select(db, Book, where = #code Pg.ilike(it.title, wanted) || it.format == .audio, order_by = #code it.title);
```

Inside a filter `it` is the row, and `it.title` is a column. An expression that doesn't mention `it`, such as `wanted`, is a parameter, evaluated in your scope each time the statement runs and cast to its Jai type's SQL type. A string isn't cast but takes the type of what it meets, so a `citext` column is compared without regard to case. Literals stay literals, and an enum literal like `.audio` takes its enum from the column it is compared with. The operators `&&`, `||`, `!`, comparisons and arithmetic become their SQL counterparts, with `== null` turning into `is null`.

For what Jai has no operator for, there are calls that exist only inside filters: `Pg.like` and `ilike`, `in` for `= any(...)`, `lower` and `upper`, and for `jsonb` columns `contains`, `has_key` and `json_path`. They always become SQL, so `Pg.lower(wanted)` is lowered by the server although it doesn't mention `it`, and calling one outside a filter is a compile error. A JSON column can also be followed into, as in `it.details.pages`, which reads the key with `->>` using the names the struct's `@json` notes give it:

```jai fragment program=../examples/postgres/library/orm.jai
    min_pages := 300;
    long, long_error := Pg.select(db, Book, where = #code it.details.pages > min_pages && Pg.has_key(it.details, "tags"), fields = "title, author");
```

`fields` narrows the columns, and the rows are then `Pg.Partial(Book, "title, author")`, which has only those two members.

`Pg.if_some` makes a filter optional. With a `Pg.Nullable` that is null it matches every row, and otherwise the condition applies, with the name standing for the value inside it:

```jai fragment program=../examples/postgres/library/orm.jai
search :: (db: *Pg.Connection, member: Pg.Nullable(s64)) {
    loans, error := Pg.select(db, Loan, where = #code Pg.if_some(member, #code it.member_id == member), order_by = #code it.id);
```

When none of this is enough, `Pg.sql("lower(%(it.title)) = lower(%title)")` puts SQL of your own into the filter, where `%(it.column)` names a column `%name` or `%(expression)` a parameter, and `%%` is a percent sign, inside quotes as well. Anything else in a filter is a compile error at that spot. To replace the table altogether, pass a query that returns the table's columns, such as `from_sql = "select * from books where author = %author"`.

`select` also takes `order_by` with `direction = .DESCENDING`, `limit` and `offset`.

## Relations

A foreign key shows up in the generated structs as a note on each side: `Loan` belongs to a `member` and a `book`, and `Member` has many `loans`. A filter can follow a belongs-to relation, to any depth, but can't filter on the many side:

```jai fragment program=../examples/postgres/library/orm.jai
    loans, error := Pg.select(db, Loan, where = #code it.member.name == reader);
```

To fetch the related rows themselves, `load_one` and `load_many` take a whole array of parents and get their relatives in one query, whatever the array's length:

```jai fragment program=../examples/postgres/library/orm.jai
    all := Pg.fetch_all(*loans, temp);
    books, books_error := Pg.load_one(db, all, "book");
    defer Pg.free(*books);
    assert(books_error.kind == .NONE, "%", Pg.error_text(books_error));

    for books.items if !it.null print("% has %\n", reader, it.value.title);
```

`books.items[i]` is the book of `all[i]`, a `Pg.Nullable` since the key may be null. `load_many` gives a list per parent instead, empty where there's nothing. Everything they return lives until you free it.

## Loops that fetch what they read

`Pg.each` is a `select` you loop over. It reads the loop body and asks only for the columns mentioned as `it.something`, plus the primary key, and it follows relations named there too:

```jai fragment program=../examples/postgres/library/orm.jai
    for Pg.each(db, Loan, *error, order_by = #code it.id) {
        print("% borrowed % ", it.member.name, it.book.title);
        print("(due back %)\n", date_text(it.due));
    }

    for Pg.each(db, Member, *error, order_by = #code it.id) {
        print("%:", it.name);
        for loan: it.loans print(" book %", loan.book_id);
        print("\n");
    }
```

The first loop reads `id` and `due` from `loans`, with the member's name and book's title coming from the same statement, one relation deep. The second loads all the members' loans with a single further query. When the database is far away and each parent has few children, `strategy = .LATERAL` does that within the first statement instead. Within a JSON document held as a struct, only the top-level keys you read are fetched.

A loop may name its variable, as in `for member: Pg.each(...)`, and then it's what `member` reads that counts. Every column is fetched when the row is used whole, by passing it to a procedure, storing it or taking its address, and also when the body calls a macro or has an `#insert`, since either can read columns the loop can't see. The statement runs when the loop starts, a failure lands in `error` and skips the body, and the result is freed when the loop ends, so copy any string you want to keep.

## Bulk loading with COPY

`insert_many` sends a statement per row. `copy_many` sends a whole array through `COPY ... FROM STDIN` in binary, which is much faster for many rows but returns only the number stored, with no ids or defaults:

```jai fragment program=../examples/postgres/library/orm.jai
    readers := Member.[.{ name = "Edsger" }, .{ name = "Barbara" }];
    stored, error := Pg.copy_many(db, readers);
```

Like `insert` it leaves defaulted and generated columns to the database. `copy_in` is the same with the statement written by you and any struct as the row, `columns` naming the members in the statement's order. In the other direction `copy_out` either decodes a binary COPY into structs, or hands each chunk of any format to a procedure as it arrives:

```jai fragment program=../examples/postgres/library/orm.jai
    copied, copy_error := Pg.copy_out(db, "copy (select id, name from members order by id) to stdout (format binary)", Line);
    defer Pg.free(*copied);
```

Binary COPY converts nothing, so a member's type has to be exactly the column's (`s32` for `int4`, `s64` for `int8`, `[] string` for `text[]` but not `varchar[]`), which the generated structs are. A column that can be null needs a `Nullable` member when reading. A `Sql_Json(T)` member is sent as `jsonb` unless it carries `@pg_json`, as generated `json` columns do, and arrays of enums are refused. A row that can't be encoded aborts the whole COPY, and the error names the row and the member. All of these also take a `*Pg.Pool`.

## Running it

```console cwd=../examples/postgres/library cache
$ jacket run orm.jai
❯ library  x86_64-unknown-linux-gnu · jaic 0.47.0
  front end                432 ms   61%
  compile-time code         68 ms   10%
  prepare output            29 ms    4%
  codegen                  106 ms   15%  direct · 4 threads
  link                      35 ms    5%  lld 23.1.8 via cc 13.3.0
  unaccounted               34 ms    5%
  output                 target/out/host/debug/orm
✓ built debug [unoptimized] in 0.70 s
  running    target/out/host/debug/orm
inserted loan 2, extended 1, removed 0
Piranesi
The Dispossessed
The Dispossessed by Ursula K. Le Guin
 loan 1 loan 2
 loan 2
Ada has The Dispossessed
Ada borrowed The Dispossessed (due back 2026-11-30)
Grace borrowed Piranesi (due back 2027-01-29)
Ada: book 2
Grace: book 3
stored 2, now 4 members, the last is Barbara
```

The settings that find the database are the ones for [typed queries](typed-queries.md#settings).
