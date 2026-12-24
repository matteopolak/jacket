// test: skip_on(.WASM, reason = "needs Extensions/Io fibers, which wasm cannot run (no stack switching)")
// The SQL the ORM writes for a filter, an order and a relation. Needs no server: tests/orm runs the
// same calls against one.
#load "internals/all.jai";

Settings :: struct {
    theme: string;
}

Account :: struct @pg_table(public.accounts) {
    id: s64;
    email: string;
    ratio: float64;
    settings: Sql_Json(Settings);
}

main :: () {
    test_filter_functions();
    print("ok\n");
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

//= stdout
//| ok
//= stderr
