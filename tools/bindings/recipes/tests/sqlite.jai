// Run by tools/bindings/recipe_tests.py for each tested version of the `sqlite` recipe.

#import "Basic";
#import "Extensions/Bindings/SQLite";

main :: () {
    print("version %\n", to_string(sqlite3_libversion()));

    db: *sqlite3;

    assert(sqlite3_open(":memory:", *db) == SQLITE_OK);
    defer sqlite3_close(db);

    assert(sqlite3_exec(db, "create table t (n integer); insert into t values (6), (7);", null, null, null) == SQLITE_OK);

    statement: *sqlite3_stmt;

    assert(sqlite3_prepare_v2(db, "select sum(n) from t", -1, *statement, null) == SQLITE_OK);
    defer sqlite3_finalize(statement);

    assert(sqlite3_step(statement) == SQLITE_ROW);
    assert(sqlite3_column_int(statement, 0) == 13);

    print("ok\n");
}
