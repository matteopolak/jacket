// A hand-written stand-in for a generated db/schema.jai over tests/typed/schema.sql.
#scope_file

Pg :: #import "Extensions/Postgres";
#import "Extensions/Json";

#scope_export

Mood :: enum {
    sad;
    ok;
    happy;
}

Settings :: struct @Json(rename_all="camelCase") {
    theme: string;
    font_size := 14; @Json(default, rename="font_size")
    line_height: int; @Json(default, skip_serializing_if="zero")
    beta: Json_Field(bool);
}

User :: struct @PgTable("public.users") @PgHasMany("posts", "Post", columns("author_id"), references("id")) {
    id: s64; @PgPrimaryKey @PgDefault
    email: string;
    display_name: Pg.Nullable(string);
    created_at: Pg.Timestamp; @PgDefault
    settings: Pg.Nullable(Pg.Sql_Json(Settings));
    mood: Mood; @PgDefault
    score: s32; @PgDefault
    tags: [] string; @PgDefault
}

Post :: struct @PgTable("public.posts") @PgBelongsTo("author", "User", columns("author_id"), references("id")) {
    id: s64; @PgPrimaryKey @PgDefault
    author_id: s64;
    title: string;
    body: Pg.Nullable(string);
    created_at: Pg.Timestamp; @PgDefault
}

Team :: struct @PgTable("public.teams") @PgHasMany("members", "Member", columns("org", "team_code"), references("org", "code")) {
    org: string; @PgPrimaryKey
    code: s32; @PgPrimaryKey
    name: string;
}

Member :: struct @PgTable("public.members") @PgBelongsTo("team", "Team", columns("org", "team_code"), references("org", "code")) {
    id: s64; @PgPrimaryKey @PgDefault
    org: string;
    team_code: Pg.Nullable(s32);
    name: string;
}

/// Table public.channels.
Channel :: struct @PgTable("public.channels") @PgHasMany("messages", "Message", columns("channel"), references("name")) {
    /// citext, not null
    name: string; @PgPrimaryKey
    /// citext, not null
    topic: string; @PgDefault
}

/// Table public.messages.
Message :: struct @PgTable("public.messages") @PgBelongsTo("source", "Channel", columns("channel"), references("name")) {
    /// bigint, not null
    id: s64; @PgPrimaryKey @PgDefault
    /// citext, not null
    channel: string;
    /// citext[], not null
    labels: [] string; @PgDefault
    /// inet, nullable
    host: Pg.Nullable(string);
}

/// Table public.badges.
Badge :: struct @PgTable("public.badges") @PgHasMany("awards", "Award", columns("channel", "level"), references("channel", "level")) {
    /// citext, not null
    channel: string; @PgPrimaryKey
    /// integer, not null
    level: s32; @PgPrimaryKey
    /// text, not null
    title: string;
}

/// Table public.awards.
Award :: struct @PgTable("public.awards") @PgBelongsTo("badge", "Badge", columns("channel", "level"), references("channel", "level")) {
    /// bigint, not null
    id: s64; @PgPrimaryKey @PgDefault
    /// citext, not null
    channel: string;
    /// integer, not null
    level: s32;
}
