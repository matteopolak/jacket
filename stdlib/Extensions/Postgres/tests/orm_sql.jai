// test: skip_on(.WASM, reason = "needs Extensions/Io fibers, which wasm cannot run (no stack switching)")
// The SQL the ORM writes for a filter, an order and a relation. Needs no server: tests/orm runs the
// same calls against one.
#load "internals/all.jai";

Settings :: struct {
    theme: string;
}

Account :: struct @PgTable("public.accounts") {
    id: s64;
    email: string;
    ratio: float64;
    settings: Sql_Json(Settings);
}

main :: () {
    test_filter_functions();
    test_number_literals();
    test_order_by_pruned();
    test_json_keys();
    test_note_problems();
    test_fragments();
    test_parameter_types();
    test_load_sql();
    print("ok\n");
}

Profile :: struct @Json(rename_all="camelCase") {
    nick_name: string; @Json(rename="nick")
    font_size: int;
}

Member :: struct @PgTable("public.members") {
    id: s64;
    profile: Sql_Json(Profile);
}

Old_Table :: struct @pg_table(public.old) {
    id: s64;
}

Old_Column :: struct @PgTable("public.old") {
    id: s64; @pg_default(x)
}

// A note written wrongly is reported, never read as no note.
test_note_problems :: () {
    TABLE :: #run () -> string {
        _, problem := orm_table(Old_Table);
        return problem;
    } ();

    COLUMN :: #run () -> string {
        _, problem := orm_table(Old_Column);
        return problem;
    } ();

    assert(contains(TABLE, "write `\"public.old\"`"), "%", TABLE);
    assert(contains(COLUMN, "Old_Column.id: `@PgDefault`"), "%", COLUMN);

    _, schema_problem := parse_schema_text("A :: struct @pg_table(a.b) {\n    x: s64;\n}\n");

    assert(contains(schema_problem, "line 1: A: `@PgTable`"), "%", schema_problem);
}

// A path into a json column names the keys `Json` writes, not the fields.
test_json_keys :: () {
    SQL :: #run orm_sql_text(Member, .DELETE, #code it.profile.nick_name == "a" && it.profile.font_size > 1, NO_ORDER, NO_ORDER, false, -1, 0, "", .[], .[]);

    expect_sql(SQL, "delete from \"public\".\"members\" where (((\"profile\"->>'nick') = 'a') and ((\"profile\"->>'fontSize')::int8 > 1))");
}

// What follows `where` for a filter whose parameters have `types`.
where_sql :: ($where: Code, $types: [] Type = .[]) -> string {
    SQL :: #run orm_sql_text(Account, .DELETE, where, NO_ORDER, NO_ORDER, false, -1, 0, "", types, .[]);
    PREFIX :: "delete from \"public\".\"accounts\" where ";

    assert(begins_with(SQL, PREFIX), SQL);

    return advance(SQL, PREFIX.count);
}

expect_sql :: (got: string, wanted: string, loc := #caller_location) {
    assert(got == wanted, "\n got: %\nwant: %", got, wanted, loc = loc);
}

// A filter function is SQL whatever its arguments are, not only when they read `it`.
test_filter_functions :: () {
    expect_sql(where_sql(#code Pg.lower(it.email) != Pg.lower(name)), "(lower(\"email\") <> lower(% ))");
    expect_sql(where_sql(#code it.email == upper(name)), "(\"email\" = upper(% ))");
    expect_sql(where_sql(#code Pg.like(name, "a%") && Pg.ilike(name, "b%")), "((%  like 'a%') and (%  ilike 'b%'))");
    expect_sql(where_sql(#code Pg.in(wanted, ids)), "(%  = any(% ))");
    expect_sql(where_sql(#code !Pg.in(wanted, ids)), "not ((%  = any(% )))");
    expect_sql(where_sql(#code Pg.if_some(team, #code Pg.sql("%(it.id) = %team"))), "(%  or (\"id\" = % ))");
    expect_sql(where_sql(#code Pg.if_some(team, #code flag)), "(%  or % )");
    // Anything else that does not read `it` is still one parameter.
    expect_sql(where_sql(#code it.email == trim(name)), "(\"email\" = % )");
}

// A number literal keeps its value and stays a float or an integer.
test_number_literals :: () {
    expect_sql(where_sql(#code it.ratio > 2.0), "(\"ratio\" > 2.0)");
    expect_sql(where_sql(#code it.id / 2.0 > 1), "((\"id\" / 2.0) > 1)");
    expect_sql(where_sql(#code it.ratio < 1.0e-7), "(\"ratio\" < 1e-07)");
    expect_sql(where_sql(#code it.ratio < 0.1234567890123), "(\"ratio\" < 0.1234567890123)");
    expect_sql(where_sql(#code it.ratio > -1.5), "(\"ratio\" > -1.5)");
    expect_sql(where_sql(#code it.ratio < 1.0e300), "(\"ratio\" < 1e+300)");
    expect_sql(where_sql(#code it.ratio < 0h7ff0000000000000), "(\"ratio\" < 'Infinity'::float8)");
    expect_sql(where_sql(#code it.ratio < 0h7ff8000000000000), "(\"ratio\" < 'NaN'::float8)");
    expect_sql(where_sql(#code it.id < 18446744073709551615), "(\"id\" < 18446744073709551615)");
    expect_sql(where_sql(#code it.id > -5), "(\"id\" > -5)");
}

// `Pg.each` selects a document read only for its nullness as an expression under the column's name,
// and a bare name in `order by` means that output: the sort key names the table's column.
test_order_by_pruned :: () {
    order_sql :: ($order: Code, $from_sql := "") -> string {
        SQL :: #run orm_sql_text(Account, .SELECT, EVERY_ROW, order, EVERY_ROW, false, 3, 0, from_sql, .[], .[], "id,settings:");
        return advance(SQL, find_index_from_left(SQL, " order by "));
    }

    expect_sql(order_sql(#code it.settings), " order by \"public\".\"accounts\".\"settings\" limit 3");
    expect_sql(order_sql(#code Pg.sql("%(it.settings)")), " order by (\"public\".\"accounts\".\"settings\") limit 3");
    expect_sql(order_sql(#code it.settings, "select * from accounts"), " order by orm_source.\"settings\" limit 3");
    expect_sql(order_sql(#code it.id), " order by \"id\" limit 3");
}

// `%%` in a fragment is one percent sign for the server, in quoted text too, which the scan for
// placeholders copies as it is.
test_fragments :: () {
    sent :: (sql: string) -> string {
        return rewrite_placeholders(sql).sql;
    }

    expect_sql(sent(where_sql(#code Pg.sql("%(it.id) %% 2 = %rest"))), "(\"id\" % 2 = $1 )");
    expect_sql(sent(where_sql(#code Pg.sql("%(it.email) like 'a%%' and %flag"))), "(\"email\" like 'a%' and $1 )");
    expect_sql(sent(where_sql(#code Pg.sql("%(it.email) like 'it''s 5%%'"))), "(\"email\" like 'it''s 5%')");
    expect_sql(sent(where_sql(#code Pg.sql("%(it.email) ~ E'\\'%%' and %flag"))), "(\"email\" ~ E'\\'%' and $1 )");
    expect_sql(sent(where_sql(#code Pg.sql("%(it.email) like $$a%%$$ and %flag"))), "(\"email\" like $$a%$$ and $1 )");
    expect_sql(sent(where_sql(#code Pg.sql("%flag /* 5%% */"))), "($1  /* 5% */)");

    // A parameter has no place inside quotes.
    PROBLEM :: #run -> string {
        return orm_build(Account, .DELETE, #code Pg.sql("%(it.email) like '%name'"), NO_ORDER, NO_ORDER, false, -1, 0, "", .[], .[]).problem;
    };

    assert(contains(PROBLEM, "quoted"), PROBLEM);
}

// A number is cast to its own type, so an s64 compares with an int4 column. A string takes the type
// the server infers, so it compares with a citext column by citext's rules.
test_parameter_types :: () {
    expect_sql(where_sql(#code it.id == n, .[s64]), "(\"id\" = % ::int8 )");
    // An unsigned number goes to the next wider signed type, which holds all of its values. (A u64
    // stays an int8, which keeps an index on such a column in use; above S64_MAX it is refused.)
    expect_sql(where_sql(#code it.id == n, .[u8]), "(\"id\" = % ::int2 )");
    expect_sql(where_sql(#code it.id == n, .[u16]), "(\"id\" = % ::int4 )");
    expect_sql(where_sql(#code it.id == n, .[u32]), "(\"id\" = % ::int8 )");
    expect_sql(where_sql(#code it.id == n, .[u64]), "(\"id\" = % ::int8 )");
    expect_sql(where_sql(#code Pg.in(it.id, ids), .[[] u16]), "(\"id\" = any(% ::int4[] ))");
    expect_sql(where_sql(#code it.email == name, .[string]), "(\"email\" = % )");
    expect_sql(where_sql(#code it.email == name, .[Nullable(string)]), "(\"email\" = % )");
    expect_sql(where_sql(#code Pg.in(it.email, names), .[[] string]), "(\"email\" = any(% ))");
    expect_sql(where_sql(#code Pg.in(it.id, ids), .[[] s64]), "(\"id\" = any(% ::int8[] ))");
}

// The server finds which key each related row has; a list of strings is given the column's type.
test_load_sql :: () {
    ONE :: #run orm_load_sql(Account, "id", .[s64]);
    TWO :: #run orm_load_sql(Account, "email,id", .[string, s32]);
    COLUMNS :: "select orm_row.\"id\", orm_row.\"email\", orm_row.\"ratio\", orm_row.\"settings\", orm_key.orm__key from \"public\".\"accounts\" as orm_row join unnest(";

    expect_sql(ONE, tprint("%% ::int8[]) with ordinality as orm_key(k0, orm__key) on orm_row.\"id\" = orm_key.k0", COLUMNS, "%"));
    expect_sql(TWO, tprint("%array(select \"email\" from \"public\".\"accounts\" limit 0) || %, % ::int4[]) with ordinality as orm_key(k0, k1, orm__key) on orm_row.\"email\" = orm_key.k0 and orm_row.\"id\" = orm_key.k1", COLUMNS, "%", "%"));
}

//= stdout
//| ok
//= stderr
