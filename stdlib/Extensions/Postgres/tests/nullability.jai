// test: skip_on(.WASM, reason = "needs Extensions/Io fibers, which wasm cannot run (no stack switching)")
// Which result columns the describe step says can never be NULL. The rules for one expression need no
// server; tests/typed/run.sh sets JAI_PG_TEST_PORT and DATABASE_URL (a database with
// tests/typed/schema.sql), and then whole statements are described too.
#load "internals/all.jai";

main :: () {
    test_expressions();
    test_result_lists();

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

// The select list that makes the result, in a statement as the server prints it.
test_result_lists :: () {
    expect_lists :: (body: string, wanted: ..string) {
        lists := result_lists(body);
        assert(lists.count == wanted.count, "% lists in %", lists.count, body);
        for lists assert(it == wanted[it_index], "% instead of %", it, wanted[it_index]);
    }

    expect_lists("BEGIN ATOMIC\n WITH c AS (\n         SELECT count(*) AS n\n           FROM a\n        )\n SELECT sum(b.x) AS total\n   FROM b;\nEND", "sum(b.x) AS total");
    expect_lists("BEGIN ATOMIC\n SELECT 1 AS n\nUNION ALL\n SELECT NULL::integer AS n;\nEND", "1 AS n", "NULL::integer AS n");
    expect_lists("BEGIN ATOMIC\n INSERT INTO a (x)  SELECT 1\n           FROM b\n  RETURNING NULLIF(a.x, 0) AS r;\nEND", "NULLIF(a.x, 0) AS r");
    expect_lists("BEGIN ATOMIC\n SELECT 1 AS n\nUNION\n( SELECT 2 AS n\n LIMIT 1);\nEND");

    _, keys := result_lists("BEGIN ATOMIC\n SELECT a.x\n   FROM a\n  GROUP BY ROLLUP(a.x)\n  ORDER BY a.x;\nEND");

    assert(keys == "GROUP BY ROLLUP(a.x)\n  ", keys);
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
    // The plan: outer joins, grouping sets, and what a value passes on its way to the top.
    .{ "select u.id, p.id as post from users u left join posts p on p.author_id = u.id", "-?" },
    .{ "select u.id, p.id as post from posts p right join users u on p.author_id = u.id", "-?" },
    .{ "select u.id, p.id as post from posts p full join users u on p.author_id = u.id", "??" },
    .{ "select u.id, p.id as post from users u join posts p on p.author_id = u.id", "--" },
    .{ "select org, code, count(*) as n from teams group by rollup (org, code)", "??-" },
    .{ "select org, code, count(*) as n from teams group by cube (org, code)", "??-" },
    .{ "select org, name, count(*) as n from teams group by grouping sets ((org, name), (org))", "-?-" },
    .{ "select org, name, count(*) as n from teams group by org, rollup (name) order by n", "-?-" },
    .{ "select t.org, m.name from teams t join members m on m.org = t.org group by cube (t.org, m.name)", "??" },
    .{ "select u.id, p.id as post from users u left join posts p on p.author_id = u.id where p.id is null", "-?" },
    .{ "with c as materialized (select u.id, p.id as post, p.title from users u left join posts p on p.author_id = u.id) select c.id, c.post, c.title from c", "-??" },
    .{ "with c as materialized (select u.id, u.email from users u join posts p on p.author_id = u.id) select c.id, c.email from c", "--" },
    .{ "with c as materialized (select id, title from posts), d as materialized (select u.id, c.title from users u left join c on c.id = u.id) select d.id, d.title from d", "-?" },
    .{ "with c as materialized (select org, code from teams group by rollup (org, code)) select org, code from c", "??" },
    .{ "select s.post, s.id from (select p.id as post, u.id from users u left join posts p on p.author_id = u.id offset 0) s where s.id < 5", "?-" },
    .{ "select s.n, t.name from teams t left join (select count(*) as n, org from members group by org) s on s.org = t.org", "?-" },
    .{ "select s.one, t.name from teams t left join (select 1 as one, org from members) s on s.org = t.org", "?-" },
    .{ "select 1 as n union all select null::int", "?" },
    .{ "select 1 as n union all select null::int order by 1", "?" },
    .{ "select 1 as n union all select 2 order by 1", "-" },
    .{ "select distinct count(*) as n from posts group by author_id", "-" },
    .{ "select u.id, p.author_id, p.title from users u left join posts p on p.author_id = u.id where p.author_id is null", "-??" },
    .{ "select u.id, r.kind from users u left join readings r on r.id = u.id", "-?" },
    .{ "select u.id, r.kind from users u join readings r on r.id = u.id order by u.id", "--" },
    .{ "select id, kind from readings", "--" },
    .{ "with c as materialized (select r.kind, u.id from readings r join users u on r.id = u.id) select id, kind from c", "--" },
    .{ "select u.id, l.title from users u, lateral (select p.title from posts p where p.author_id = u.id limit 1) l", "--" },
    .{ "select u.id, l.title from users u left join lateral (select p.title from posts p where p.author_id = u.id limit 1) l on true", "-?" },
    .{ "update posts p set title = 'x' from users u left join members m on m.id = u.id where u.id = p.author_id returning p.id, u.email, m.name", "--?" },
    // The select list, for what the plan names no expression of.
    .{ "select coalesce(display_name, 'x') as name, count(*) as n from users group by rollup (coalesce(display_name, 'x'))", "?-" },
    .{ "with c as (select count(*) as n from posts) select sum(b.score) as total from users b", "?" },
    .{ "with c as materialized (select count(*) as n from posts) select exists (select 1 from posts) as any, max(n) as most from c", "-?" },
    .{ "select exists (select 1 from posts) as n union all select null::bool", "?" },
    .{ "select exists (select 1 from posts) as n union all select exists (select 1 from users)", "-" },
    .{ "select null::bool as n union all select exists (select 1 from posts)", "?" },
    .{ "insert into posts (author_id, title) select 1, 'x' from users where exists (select 1 from posts) returning nullif(id, 0) as r, title", "?-" },
    .{ "insert into posts (author_id, title) select 1, 'x' returning exists (select 1 from users) as any, nullif(id, 0) as r", "-?" },
    .{ "select exists (select 1 from posts) as any, org from teams group by rollup (org)", "-?" },
    .{ "select id, exists (select 1 from posts) as \"a returning FROM b\" from users where email = 'union SELECT 1'", "--" },
];

//= stdout
//| ok
//= stderr
