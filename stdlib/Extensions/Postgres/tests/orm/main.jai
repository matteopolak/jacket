// The ORM against tests/typed/schema.sql. Built by run.sh with DATABASE_URL and JACKET_PG_ROOT set.
#import "Basic";
Io :: #import "Extensions/Io";
Pg :: #import "Extensions/Postgres";

using Pg; // `for` over a result finds its `for_expansion` only with the namespace in scope

#import "Extensions/System";
#load "db/schema.jai";

failures := 0;

check :: (ok: bool, what: string, loc := #caller_location) {
    if ok return;

    failures += 1;
    print("FAILED (line %): %\n", loc.line_number, what);
}

main :: () {
    Io.io_run(() {
        config, error := Pg.parse_config(environment_variable("DATABASE_URL"));

        assert(error.kind == .NONE);
        db:, error = Pg.connect(config);

        assert(error.kind == .NONE, "%", Pg.error_text(error));
        defer Pg.close(db);

        test_select(db);
        test_json_and_sql(db);
        test_relations(db);
        test_case_insensitive(db);
        test_writes(db);
        test_json_maybe(db);
        test_copy(db);
        test_each(db);
    });

    if failures {
        print("% failures\n", failures);
        exit(1);
    }

    print("ok\n");
}

test_select :: (db: *Pg.Connection) {
    // Every row, in order.
    users, error := Pg.select(db, User, order_by = #code it.id);
    all := Pg.fetch_all(*users);

    check(error.kind == .NONE && all.count == 2 && all[0].email == "a@example.com" && all[1].display_name.null, Pg.error_text(error));
    Pg.free(*users);

    // Columns, literals and parameters (an s64 against an int4 column).
    min_score := 0;
    domain := "%@example.com";

    users, error = Pg.select(db, User, where = #code it.score >= min_score && Pg.like(it.email, domain) && it.display_name != null);
    count := 0;

    for users {
        count += 1;
        check(it.email == "a@example.com", it.email);
    }

    check(error.kind == .NONE && count == 1, Pg.error_text(error));
    Pg.free(*users);

    // Chosen columns: the rows are Partial(User, "id, email"), which has only those fields.
    contacts, contacts_error := Pg.select(db, User, order_by = #code it.id, fields = "id, email");
    picked := Pg.fetch_all(*contacts);

    #assert type_of(picked[0]) == Pg.Partial(User, "id, email");
    #assert type_info(type_of(picked[0])).members.count == 2;
    check(contacts_error.kind == .NONE && picked.count == 2 && picked[1].email == "b@example.com" && picked[0].id == 1, Pg.error_text(contacts_error));
    Pg.free(*contacts);

    // Descending, limit and offset.
    users, error = Pg.select(db, User, order_by = #code it.id, direction = .DESCENDING, limit = 1);
    all = Pg.fetch_all(*users);
    check(error.kind == .NONE && all.count == 1 && all[0].email == "b@example.com", Pg.error_text(error));
    Pg.free(*users);

    // Pg.in, Pg.lower, negation and arithmetic.
    ids := s64.[1, 2, 3];

    users, error = Pg.select(db, User, where = #code Pg.in(it.id, ids) && !(Pg.lower(it.email) == "b@example.com") && it.id * 2 < 10);
    all = Pg.fetch_all(*users);
    check(error.kind == .NONE && all.count == 1 && all[0].id == 1, Pg.error_text(error));
    Pg.free(*users);

    // A float literal divides as a float: 1 / 2.0 is not 0.
    users, error = Pg.select(db, User, where = #code it.id / 2.0 == 0.5);
    check(error.kind == .NONE && users.result.row_count == 1, tprint("a division by 2.0: % rows, %", users.result.row_count, Pg.error_text(error)));
    Pg.free(*users);

    // Unsigned parameters keep their large values.
    large: u32 = 4_000_000_000;
    half: u16 = 40_000;
    larges := u32.[1, 4_000_000_000];

    users, error = Pg.select(db, User, where = #code it.id < large && it.score < half && Pg.in(it.id, larges));
    check(error.kind == .NONE && users.result.row_count == 1, tprint("unsigned parameters: % rows, %", users.result.row_count, Pg.error_text(error)));
    Pg.free(*users);

    // A json field, by its document key.
    users, error = Pg.select(db, User, where = #code it.settings.theme == "dark" && it.settings.font_size > 10);
    all = Pg.fetch_all(*users);
    check(error.kind == .NONE && all.count == 1 && all[0].id == 1, Pg.error_text(error));
    Pg.free(*users);

    // An optional filter: no value matches everything.
    wanted := Pg.Nullable(s64).{ null = true };

    users, error = Pg.select(db, User, where = #code Pg.if_some(wanted, #code it.id == wanted));
    all = Pg.fetch_all(*users);
    check(error.kind == .NONE && all.count == 2, Pg.error_text(error));
    Pg.free(*users);

    wanted = .{ value = 2 };
    users, error = Pg.select(db, User, where = #code Pg.if_some(wanted, #code it.id == wanted));
    all = Pg.fetch_all(*users);
    check(error.kind == .NONE && all.count == 1 && all[0].id == 2, Pg.error_text(error));
    Pg.free(*users);
}

Theme_Only :: struct {
    theme: string;
}

ids_of :: (rows: [] User) -> [..] s64 {
    ids: [..] s64;
    ids.allocator = temp;

    for rows array_add(*ids, it.id);

    return ids;
}

// The jsonb operators, raw fragments and a raw source.
test_json_and_sql :: (db: *Pg.Connection) {
    dark := Theme_Only.{ theme = "dark" };

    users, error := Pg.select(db, User, where = #code Pg.contains(it.settings, dark));
    all := Pg.fetch_all(*users);

    check(error.kind == .NONE && all.count == 1 && all[0].id == 1, Pg.error_text(error));
    Pg.free(*users);

    users, error = Pg.select(db, User, where = #code Pg.has_key(it.settings, "font_size") || Pg.json_path(it.settings, "$.theme ? (@ == \"light\")"));
    all = Pg.fetch_all(*users);
    check(error.kind == .NONE && all.count == 1 && all[0].id == 1, Pg.error_text(error));
    Pg.free(*users);

    // A fragment with a column, a named parameter and an expression.
    email := "A@EXAMPLE.COM";

    users, error = Pg.select(db, User, where = #code it.id > 0 && Pg.sql("lower(%(it.email)) = lower(%email) and %(it.settings.font_size) > %(10 + 2)"));
    all = Pg.fetch_all(*users);
    check(error.kind == .NONE && all.count == 1 && all[0].id == 1, Pg.error_text(error));
    Pg.free(*users);

    // `%%` is one percent sign inside quotes too.
    users, error = Pg.select(db, User, where = #code Pg.sql("%(it.email) || chr(37) = 'a@example.com%%' and %(it.id) %% 2 = 1"));
    check(error.kind == .NONE && users.result.row_count == 1, tprint("a quoted percent sign: % rows", users.result.row_count));
    Pg.free(*users);

    // A raw source returning the table's columns.
    first := 2;

    users, error = Pg.select(db, User, from_sql = "select * from users where id >= %first", order_by = #code it.id);
    all = Pg.fetch_all(*users);
    ids := ids_of(all);

    check(error.kind == .NONE && ids.count == 1 && ids[0] == 2, Pg.error_text(error));
    Pg.free(*users);
}

// Filters through a to-one relation, and loading both directions in one query each.
test_relations :: (db: *Pg.Connection) {
    owner := "a@example.com";

    posts, error := Pg.select(db, Post, where = #code it.author.email == owner && it.author.settings.theme == "dark", order_by = #code it.id);
    all_posts := Pg.fetch_all(*posts);

    check(error.kind == .NONE && all_posts.count == 2 && all_posts[0].title == "hello", Pg.error_text(error));

    // An enum literal takes its type from the column it is compared with, directly or through a
    // relation.
    happy:, error = Pg.select(db, Post, where = #code it.author.mood == .happy && .sad != it.author.mood);

    check(error.kind == .NONE && happy.result.row_count == 2, Pg.error_text(error));
    Pg.free(*happy);

    calm:, error = Pg.select(db, User, where = #code it.mood == .ok);
    all_calm := Pg.fetch_all(*calm);

    check(error.kind == .NONE && all_calm.count == 1 && all_calm[0].email == "b@example.com", Pg.error_text(error));
    Pg.free(*calm);

    authors:, error = Pg.load_one(db, all_posts, "author");

    check(error.kind == .NONE && authors.items.count == 2 && !authors.items[0].null && authors.items[1].value.email == "a@example.com", Pg.error_text(error));
    Pg.free(*authors);
    Pg.free(*posts);

    users:, error = Pg.select(db, User, order_by = #code it.id);
    all_users := Pg.fetch_all(*users);

    // Alice twice: parents sharing a key share their items.
    parents := User.[all_users[0], all_users[1], all_users[0]];
    written:, error = Pg.load_many(db, parents, "posts");

    check(error.kind == .NONE && written.items.count == 3, Pg.error_text(error));
    check(written.items[0].count == 2 && written.items[1].count == 0 && written.items[2].count == 2, "post counts");
    check(written.items[0][0].author_id == all_users[0].id && written.items[0][1].title != "", "post rows");
    Pg.free(*written);
    Pg.free(*users);

    // A key on two columns: (org, team_code) to (org, code); a null part matches nothing.
    members:, error = Pg.select(db, Member, order_by = #code it.id);
    all_members := Pg.fetch_all(*members);
    teams:, error = Pg.load_one(db, all_members, "team");

    check(error.kind == .NONE && teams.items.count == 4, Pg.error_text(error));
    check(teams.items[0].value.name == "red" && teams.items[1].value.name == "green" && teams.items[2].value.name == "red" && teams.items[3].null, "teams by two columns");
    Pg.free(*teams);

    team_rows:, error = Pg.select(db, Team, order_by = #code it.name);
    all_teams := Pg.fetch_all(*team_rows); // blue, green, red
    on_team:, error = Pg.load_many(db, all_teams, "members");

    check(error.kind == .NONE && on_team.items.count == 3, Pg.error_text(error));
    check(on_team.items[0].count == 0 && on_team.items[1].count == 1 && on_team.items[1][0].name == "bob" && on_team.items[2].count == 2, "members by two columns");
    Pg.free(*on_team);
    Pg.free(*team_rows);
    Pg.free(*members);
}

// A string parameter takes the type of the column it meets, so `citext` compares as `citext`: in a
// filter, in a list, and as the key of a relation.
test_case_insensitive :: (db: *Pg.Connection) {
    name := "GENERAL";
    channels, error := Pg.select(db, Channel, where = #code it.name == name);

    check(error.kind == .NONE && channels.result.row_count == 1, tprint("citext == a string: % rows, %", channels.result.row_count, Pg.error_text(error)));
    Pg.free(*channels);

    names := string.["GENERAL", "RANDOM", "a \"quoted\\ name"];

    channels, error = Pg.select(db, Channel, where = #code Pg.in(it.name, names), order_by = #code it.name);
    all_channels := Pg.fetch_all(*channels);

    check(error.kind == .NONE && all_channels.count == 2, tprint("citext in strings: % rows, %", all_channels.count, Pg.error_text(error)));
    Pg.free(*channels);

    counted, count_error := Pg.query_scalar(db, "select count(*) from channels where name = any(%)", names);

    check(count_error.kind == .NONE && counted == 2, tprint("Pg.query with a list for citext: %, %", counted, Pg.error_text(count_error)));

    labels := string.["news"];
    messages:, error = Pg.select(db, Message, where = #code it.labels == labels);

    check(error.kind == .NONE && messages.result.row_count == 1, tprint("citext[] == strings: % rows, %", messages.result.row_count, Pg.error_text(error)));
    Pg.free(*messages);

    messages, error = Pg.select(db, Message, order_by = #code it.id);
    all_messages := Pg.fetch_all(*messages);

    Pg.free(*messages);
    check(error.kind == .NONE && all_messages.count == 3, Pg.error_text(error));

    sources:, error = Pg.load_one(db, all_messages, "source");

    check(error.kind == .NONE && sources.items.count == 3, Pg.error_text(error));
    for sources.items check(!it.null && it.value.name == (ifx it_index < 2 then "General" else "random"), tprint("the channel of message %: %", it_index, it));

    Pg.free(*sources);

    lists:, error = Pg.load_many(db, all_channels, "messages");

    check(error.kind == .NONE && lists.items.count == 2 && lists.items[0].count == 2 && lists.items[1].count == 1, tprint("messages of each channel: %, %", lists.items, Pg.error_text(error)));
    Pg.free(*lists);

    // The same through a key on two columns.
    awards:, error = Pg.select(db, Award, order_by = #code it.id);
    all_awards := Pg.fetch_all(*awards);

    Pg.free(*awards);
    badges:, error = Pg.load_one(db, all_awards, "badge");

    check(error.kind == .NONE && badges.items.count == 3 && badges.items[0].value.title == "gold" && badges.items[1].value.title == "gold" && badges.items[2].value.title == "tin", tprint("badges by two columns: %, %", badges.items, Pg.error_text(error)));
    Pg.free(*badges);

    // A column of a type with no Jai type of its own takes a string too.
    host := Pg.some("10.0.0.1");
    changed:, error = Pg.update(db, Message, set = #code it.host = host, where = #code it.channel == name);

    check(error.kind == .NONE && changed == 2, tprint("inet = a string: %, %", changed, Pg.error_text(error)));
    sent:, error = Pg.insert(db, Message.{ channel = "random", host = host });

    check(error.kind == .NONE && sent.host.value == "10.0.0.1", Pg.error_text(error));
}

test_writes :: (db: *Pg.Connection) {
    user := User.{ email = "orm@example.com" };
    user.display_name = .{ value = "Orm" };

    inserted, error := Pg.insert(db, user);

    check(error.kind == .NONE && inserted.id > 2 && inserted.email == "orm@example.com" && inserted.mood == .ok && inserted.score == 0, Pg.error_text(error));

    bump := 5;
    changed:, error = Pg.update(db, User, set = #code {
        it.score = bump;
        it.display_name = null;
    }, where = #code it.id == inserted.id);

    check(error.kind == .NONE && changed == 1, Pg.error_text(error));

    // One assignment needs no braces.
    changed, error = Pg.update(db, User, set = #code it.score = it.score + 1, where = #code it.id == inserted.id);
    check(error.kind == .NONE && changed == 1, Pg.error_text(error));

    users:, error = Pg.select(db, User, where = #code it.id == inserted.id);
    all := Pg.fetch_all(*users);

    check(error.kind == .NONE && all.count == 1 && all[0].score == 6 && all[0].display_name.null, Pg.error_text(error));
    Pg.free(*users);

    // A filter function is SQL even where it does not read `it`.
    kept := "ORM@example.com";
    others:, error = Pg.select(db, User, where = #code Pg.lower(it.email) != Pg.lower(kept));

    check(error.kind == .NONE && others.result.row_count == 2, tprint("lower of a parameter: % rows", others.result.row_count));
    Pg.free(*others);

    wanted := Pg.some(inserted.id);

    users, error = Pg.select(db, User, where = #code Pg.if_some(wanted, #code Pg.sql("%(it.id) = %wanted")));
    check(error.kind == .NONE && users.result.row_count == 1, tprint("a fragment inside if_some: % rows", users.result.row_count));
    Pg.free(*users);

    gone:, error = Pg.delete(db, User, where = #code it.id == inserted.id);

    check(error.kind == .NONE && gone == 1, Pg.error_text(error));
}

// A Json_Field field's three states. User 1's settings have no "beta" key, user 2 has no settings.
test_json_maybe :: (db: *Pg.Connection) {
    users, error := Pg.select(db, User, where = #code it.settings.beta.state == .MISSING);
    all := Pg.fetch_all(*users);

    check(error.kind == .NONE && all.count == 1 && all[0].id == 1 && all[0].settings.value.value.beta.state == .MISSING, Pg.error_text(error));
    Pg.free(*users);

    user := User.{ email = "maybe@example.com" };
    user.settings = .{ value = .{ value = .{ theme = "x", beta = .{ state = .NULL } } } };

    with_null, error = := Pg.insert(db, user);
    check(error.kind == .NONE, Pg.error_text(error));

    users, error = Pg.select(db, User, where = #code it.settings.beta.state == .NULL);
    all = Pg.fetch_all(*users);
    check(error.kind == .NONE && all.count == 1 && all[0].id == with_null.id && all[0].settings.value.value.beta.state == .NULL, Pg.error_text(error));
    Pg.free(*users);

    user.email = "set@example.com";
    user.settings.value.value.beta = .{ state = .SET, value = true };

    with_value, error = := Pg.insert(db, user);
    check(error.kind == .NONE, Pg.error_text(error));

    // `.value` is the key itself.
    users, error = Pg.select(db, User, where = #code it.settings.beta.state == .SET && it.settings.beta.value == true);
    all = Pg.fetch_all(*users);
    check(error.kind == .NONE && all.count == 1 && all[0].id == with_value.id, Pg.error_text(error));
    Pg.free(*users);

    // User 2 (no settings) has no state, so it matches every `!=`.
    users, error = Pg.select(db, User, where = #code it.settings.beta.state != .SET, order_by = #code it.id);
    all = Pg.fetch_all(*users);
    ids := ids_of(all);

    check(error.kind == .NONE && ids.count == 3 && ids[0] == 1 && ids[1] == 2 && ids[2] == with_null.id, Pg.error_text(error));
    Pg.free(*users);

    gone:, error = Pg.delete(db, User, where = #code it.id == with_null.id || it.id == with_value.id);

    check(error.kind == .NONE && gone == 2, Pg.error_text(error));
}

Copy_Row :: struct {
    n: Pg.Numeric;
    j: Pg.Sql_Json(Settings); @pg_json
    jb: Pg.Nullable(Pg.Sql_Json(Settings));
    b: [] u8;
    at: Pg.Timestamp;
    a: [] s64;
    m: Mood;
    f: float64;
    i: s32;
    t: Pg.Nullable(string);
}

// Binary COPY: the ORM's copy_many, and copy_in over a table with one column of each kind.
test_copy :: (db: *Pg.Connection) {
    users: [3] User;
    for *users {
        it.email = tprint("copy%@example.com", it_index);
        it.display_name.null = true;
        it.settings.null = true;
    }

    users[1].display_name = .{ value = "Copied" };
    users[1].settings = .{ value = .{ value = .{ theme = "copied" } } };

    stored, error := Pg.copy_many(db, users);

    check(error.kind == .NONE && stored == 3, Pg.error_text(error));

    copied:, error = Pg.select(db, User, where = #code Pg.like(it.email, "copy%@example.com"), order_by = #code it.email);
    all := Pg.fetch_all(*copied);

    check(error.kind == .NONE && all.count == 3 && all[1].display_name.value == "Copied" && all[0].display_name.null && all[2].mood == .ok, Pg.error_text(error));
    Pg.free(*copied);

    gone:, error = Pg.delete(db, User, where = #code Pg.like(it.email, "copy%@example.com"));

    check(error.kind == .NONE && gone == 3, Pg.error_text(error));

    error = Pg.execute_script(db, "create temp table copy_kinds (n numeric, j json, jb jsonb, b bytea, at timestamptz, a int8[], m mood, f float8, i int4, t text)");
    check(error.kind == .NONE, Pg.error_text(error));

    rows: [2] Copy_Row;
    rows[0] = .{ n = .{ "-12345.0067" }, b = .[1, 0, 255], at = .{ 86_400_000_000 }, a = .[3, -4], m = .happy, f = 2.5, i = -7 };
    rows[0].j.value = .{ theme = "dark" };
    rows[0].jb = .{ value = .{ value = .{ theme = "light", font_size = 9 } } };
    rows[0].t = .{ value = "tab\there" };
    rows[1] = .{ n = .{ "0.000" }, m = .sad, i = 2_000_000_000 };
    rows[1].jb.null = true;
    rows[1].t.null = true;

    stored, error = Pg.copy_in(db, "copy copy_kinds from stdin (format binary)", rows);
    check(error.kind == .NONE && stored == 2, Pg.error_text(error));

    // copy_kinds.i: a bare `i` would sort by the i::text column, in the server's collation.
    text, error = := Pg.query_dynamic(db, "select n::text, j::text, jb->>'theme', encode(b, 'hex'), (at at time zone 'UTC')::date::text, a::text, m::text, f::text, i::text, t from copy_kinds order by copy_kinds.i");
    defer Pg.free(*text);
    check(error.kind == .NONE && text.row_count == 2, Pg.error_text(error));

    before := failures;

    if text.row_count == 2 {
        expected := string.["-12345.0067", "{\"theme\":\"dark\",\"font_size\":14}", "light", "0100ff", "2000-01-02", "{3,-4}", "happy", "2.5", "-7", "tab\there"];

        for expected {
            got := Pg.get(*text, 0, it_index, string);
            check(got == it, tprint("column %: % instead of %", it_index, got, it));
        }

        check(Pg.get(*text, 1, 0, string) == "0.000" && Pg.is_null(*text, 1, 2) && Pg.is_null(*text, 1, 9), "the second row");
    }

    if failures != before {
        for row: 0..text.row_count - 1 {
            print("copy_kinds row %:", row);
            for 0..9 print(" [%]", ifx Pg.is_null(*text, row, it) then "null" else Pg.get(*text, row, it, string));
            print("\n");
        }
    }

    // Enough rows for several chunks.
    many := NewArray(5000, Copy_Row,, temp);
    for *many it.* = rows[0];

    stored, error = Pg.copy_in(db, "copy copy_kinds from stdin (format binary)", many);
    check(error.kind == .NONE && stored == many.count, Pg.error_text(error));

    // A wrong width is the server's error, not a corrupt row.
    Wide :: struct {
        i: s64;
    }

    wide := Wide.[.{ 1 }];

    stored, error = Pg.copy_in(db, "copy copy_kinds (i) from stdin (format binary)", wide);
    check(error.kind == .SERVER, "an s64 into int4 should fail");
}

// Pg.each reads only the columns its loop body uses (run.sh checks the cached statement).
test_each :: (db: *Pg.Connection) {
    error: Pg.Pg_Error;
    emails: [..] string;
    emails.allocator = temp;
    min := 0;

    for Pg.each(db, User, *error, where = #code it.score >= min, order_by = #code it.id) {
        array_add(*emails, copy_string(it.email,, temp));
        check(it.id == it_index + 1, "ids in order");
    }

    check(error.kind == .NONE && emails.count == 2 && emails[0] == "a@example.com", Pg.error_text(error));

    // A loop variable with a name of its own prunes by that name, and `it` in the body is then
    // somebody else's, here an outer loop's.
    Outer :: struct {
        first: string;
    }

    outers := Outer.[.{ "x" }];
    seen: [..] string;
    seen.allocator = temp;

    for outers {
        for user: Pg.each(db, User, *error, order_by = #code it.id) {
            check(it.first == "x", "the outer loop's it");
            array_add(*seen, copy_string(user.email,, temp));
        }
    }

    check(error.kind == .NONE && seen.count == 2 && seen[0] == "a@example.com", tprint("a named loop inside a loop: %", seen));

    // Two bodies of the same text, where `it` is each row in one and the outer loop's in the
    // other: each loop reads its own columns.
    Sender :: struct {
        email: string;
    }

    senders := Sender.[.{ "outer@example.com" }];
    rows_seen: [..] string;
    rows_seen.allocator = temp;
    outer_seen: [..] string;
    outer_seen.allocator = temp;

    for senders {
        {
            list := *rows_seen;

            for Pg.each(db, User, *error, order_by = #code it.id) {
                array_add(list, copy_string(it.email,, temp));
            }
        }

        {
            list := *outer_seen;

            for user: Pg.each(db, User, *error, order_by = #code it.id) {
                array_add(list, copy_string(it.email,, temp));
            }
        }
    }

    check(error.kind == .NONE && rows_seen.count == 2 && rows_seen[0] == "a@example.com", tprint("the row's it: %", rows_seen));
    check(outer_seen.count == 2 && outer_seen[0] == "outer@example.com" && outer_seen[1] == "outer@example.com", tprint("the outer it: %", outer_seen));

    // Relations work through the name too.
    named := 0;

    for post: Pg.each(db, Post, *error, order_by = #code it.id) {
        if post.author.email == "a@example.com" && post.title.count > 0 named += 1;
    }

    check(error.kind == .NONE && named == 2, tprint("a named loop variable: % posts", named));

    // Code inserted into the body may read any column.
    inserted := 0;
    snippet :: #code if it.email != "" inserted += 1;

    for Pg.each(db, User, *error, order_by = #code it.id) {
        #insert,scope() snippet;
    }

    check(error.kind == .NONE && inserted == 2, tprint("an inserted snippet: % emails", inserted));

    // So may a macro the body calls, through a backtick.
    mailed := 0;

    count_mail :: (count: *s64) #expand {
        if `it.email != "" count.* += 1;
    }

    for Pg.each(db, User, *error, order_by = #code it.id) {
        count_mail(*mailed);
    }

    check(error.kind == .NONE && mailed == 2, tprint("a macro reading the row: % emails", mailed));

    // `it` used whole fetches everything.
    users: [..] User;
    users.allocator = temp;

    // (Its strings read from the result, which the loop frees, so check them inside.)
    for Pg.each(db, User, *error, where = #code it.id == 1) {
        array_add(*users, it);
        check(users[0].settings.value.value.theme == "dark", "the whole row");
    }

    check(error.kind == .NONE && users.count == 1 && users[0].mood == .happy, Pg.error_text(error));

    // A pruned document decodes by the keys of the whole one, the struct's `rename_all` included.
    error = Pg.execute_script(db, "update users set settings = settings || '{\"lineHeight\": 3}' where id = 1");

    heights := 0;

    for Pg.each(db, User, *error, where = #code it.settings.line_height == 3) {
        if !it.settings.null heights += it.settings.value.value.line_height;
    }

    check(error.kind == .NONE && heights == 3, tprint("a renamed key in a pruned document: %, %", heights, Pg.error_text(error)));

    error = Pg.execute_script(db, "update users set settings = settings - 'lineHeight' where id = 1");

    // Only `theme` of the settings document is fetched; a null document stays null.
    themes: [..] string;
    themes.allocator = temp;

    for Pg.each(db, User, *error, order_by = #code it.id) {
        if it.settings.null array_add(*themes, "none");
        else array_add(*themes, copy_string(it.settings.value.value.theme,, temp));

        // A key the document lacks stays missing, apart from a key holding null.
        if !it.settings.null check(it.settings.value.value.beta.state == .MISSING && it.settings.value.value.font_size == 16, "beta should be missing");
    }

    check(error.kind == .NONE && themes.count == 2 && themes[0] == "dark" && themes[1] == "none", Pg.error_text(error));

    // The order is that of the column, not of what the loop reads of it: of the two new users, the
    // second one inserted has the smaller document.
    smaller := User.{ email = "smaller@example.com" };
    smaller.settings = .{ value = .{ value = .{ theme = "a" } } };
    larger := User.{ email = "larger@example.com" };
    larger.settings = .{ value = .{ value = .{ theme = "b" } } };
    larger, error = Pg.insert(db, larger);
    smaller, error = Pg.insert(db, smaller);
    first_ids: [..] s64;
    first_ids.allocator = temp;

    for Pg.each(db, User, *error, where = #code it.id > 2, order_by = #code it.settings, limit = 1) {
        if !it.settings.null array_add(*first_ids, it.id);
    }

    check(error.kind == .NONE && first_ids.count == 1 && first_ids[0] == smaller.id, tprint("ordered by a pruned document: % instead of %", first_ids, smaller.id));
    Pg.delete(db, User, where = #code it.id > 2);

    // A field of a to-one relation, read in the loop, comes from a subquery in the same statement.
    authors := 0;

    for Pg.each(db, Post, *error, order_by = #code it.id) {
        check(it.author.email == "a@example.com" && it.title.count > 0, it.author.email);
        authors += 1;
    }

    check(error.kind == .NONE && authors == 2, Pg.error_text(error));

    // A has-many relation read in the loop loads for every row in one more query.
    counts: [..] s64;
    counts.allocator = temp;

    for Pg.each(db, User, *error, order_by = #code it.id) {
        array_add(*counts, it.posts.count);
        for post: it.posts check(post.author_id == it.id && post.title.count > 0, post.title);
    }

    check(error.kind == .NONE && counts.count == 2 && counts[0] == 2 && counts[1] == 0, Pg.error_text(error));

    // The same in one statement, the related columns gathered into arrays by a lateral join.
    array_reset(*counts);

    for Pg.each(db, User, *error, order_by = #code it.id, strategy = .LATERAL) {
        array_add(*counts, it.posts.count);
        for post: it.posts check(post.author_id == it.id && post.title.count > 0, post.title);
    }

    check(error.kind == .NONE && counts.count == 2 && counts[0] == 2 && counts[1] == 0, Pg.error_text(error));

    // A failure lands in `error`, and the body never runs.
    zero := 0;
    ran := false;

    for Pg.each(db, User, *error, where = #code it.score / zero > 1) ran = it.id > 0;

    check(error.kind == .SERVER && !ran, "a division by zero should fail");
}
