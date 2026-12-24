// test: skip_on(.WASM, reason = "needs Extensions/Io fibers, which wasm cannot run (no stack switching)")
// Which result columns the describe step says can never be NULL. The rules for one expression need no
// server; tests/typed/run.sh sets JAI_PG_TEST_PORT and DATABASE_URL (a database with
// tests/typed/schema.sql), and then whole statements are described too.
#load "internals/all.jai";

main :: () {
    test_expressions();

    if environment_variable("JAI_PG_TEST_PORT") && environment_variable("DATABASE_URL") {
        Io.io_run(() {
            config, error := parse_config(environment_variable("DATABASE_URL"));

            assert(error.kind == .NONE, "%", error_text(error));

            db:, error = connect(config);

            assert(error.kind == .NONE, "%", error_text(error));
            defer close(db);

            test_statements(db);
        });
    }

    print("ok\n");
}

test_expressions :: () {
    never_null :: string.[
        "count(*)", "(count(*))", "count(DISTINCT a.x)", "count(*) FILTER (WHERE (a.x > 1))", "count(*) OVER (PARTITION BY a.x)", "count(*) FILTER (WHERE a.y) OVER w",
        "row_number() OVER (ORDER BY a.x)", "rank() OVER w", "dense_rank() OVER (?)", "EXISTS ( SELECT 1)", "EXISTS(SubPlan 1)",
        "(a.x IS NULL)", "a.x IS NOT NULL", "1", "-1.5", "'a)'::text", "true", "COALESCE(a.x, 0)", "COALESCE(a.x, count(*))",
    ];
    maybe_null :: string.[
        "(count(*) / NULLIF(sum(x), 0))", "count(*) / NULLIF(sum(x), 0)", "count(*) + a.n", "count_if(a.x)", "count(*) FILTER (WHERE a.y) + a.n",
        "row_number() OVER (ORDER BY a.x) + a.n", "rank() OVER w + a.n", "EXISTS ( SELECT 1) AND a.flag", "COALESCE(a.x, 0) + COALESCE(b.x, 0)",
        "COALESCE(a.x, count(*) / a.n)", "NULL::integer", "a.x", "sum(a.x)", "",
    ];

    for never_null assert(known_non_null(it), "% is never NULL", it);
    for maybe_null assert(!known_non_null(it), "% can be NULL", it);
}

// A statement and, for each of its columns, `-` when it is never NULL and `?` when it can be.
Case :: struct {
    sql: string;
    columns: string;
}

test_statements :: (db: *Connection) {
    failures := 0;

    for STATEMENTS {
        // Each kind of join plans the nullable side at another place.
        for setting: string.["", "set enable_hashjoin = off", "set enable_hashjoin = off; set enable_mergejoin = off", "set enable_hashagg = off"] {
            _, setting_error := query_dynamic(db, "discard all");

            assert(setting_error.kind == .NONE, "%", error_text(setting_error));

            if setting {
                setting_error = execute_script(db, setting);
                assert(setting_error.kind == .NONE, "%", error_text(setting_error));
            }

            answer := describe_value(db, .{ sql = it.sql });
            entry := get(*answer, "entry");

            assert(entry != null, "% was refused: %", it.sql, Json_Module.to_json(answer));

            described, _ := entry_from_json(entry);
            got: [..] u8;
            got.allocator = temp;

            for column: described.columns array_add(*got, ifx column.nullable then #char "?" else #char "-");

            if cast(string) got != it.columns {
                failures += 1;
                print("% instead of % for % (%)\n", cast(string) got, it.columns, it.sql, setting);
            }
        }
    }

    assert(!failures, "% statements described wrongly", failures);
}

STATEMENTS :: Case.[
    // An expression that only starts like one that is never NULL.
    .{ "select count(*) / nullif(sum(score), 0) as r, count(*) as n from users", "?-" },
];

//= stdout
//| ok
//= stderr
