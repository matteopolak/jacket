// Uses the structs `generate` wrote to db/schema.jai. Built by run.sh.
#import "Basic";
Pg :: #import "Extensions/Postgres";

Settings :: struct {
    theme: string;
}

#load "db/schema.jai";

main :: () {
    user: User;
    user.role = .admin;
    user.settings.value.value.theme = "dark";
    user.payload.value.text = "{}";

    team: Team;
    post: Post;
    event: Audit_Event;
    active: Active_User;

    assert(type_info(User).members.count == 8);
    assert(type_of(user.settings) == Pg.Nullable(Pg.Sql_Json(Settings, Pg.pack_json_options(.{ unknown_fields = .DENY }))));
    assert(type_of(user.payload) == Pg.Sql_Json(Pg.Json_Raw));
    assert(user.settings.value.value.theme == "dark");
    assert(type_of(active.id) == Pg.Nullable(s64) && type_of(post.roles) == [] Member_Role && event.id == 0 && team.id == 0);

    assert(type_info(Team).notes.count == 2 && type_info(Team).notes[0] == "PgTable(\"public.teams\")");
    assert(type_info(User).members[0].notes[0] == "PgPrimaryKey");

    print("ok\n");
}
