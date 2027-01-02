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

User :: struct @pg_table(public.users) @pg_has_many(posts:Post:author_id:id) {
    id: s64; @pg_primary_key @pg_default
    email: string;
    display_name: Pg.Nullable(string);
    created_at: Pg.Timestamp; @pg_default
    settings: Pg.Nullable(Pg.Sql_Json(Settings));
    mood: Mood; @pg_default
    score: s32; @pg_default
    tags: [] string; @pg_default
}

Post :: struct @pg_table(public.posts) @pg_belongs_to(author:author_id:User:id) {
    id: s64; @pg_primary_key @pg_default
    author_id: s64;
    title: string;
    body: Pg.Nullable(string);
    created_at: Pg.Timestamp; @pg_default
}

Team :: struct @pg_table(public.teams) @pg_has_many(members:Member:org,team_code:org,code) {
    org: string; @pg_primary_key
    code: s32; @pg_primary_key
    name: string;
}

Member :: struct @pg_table(public.members) @pg_belongs_to(team:org,team_code:Team:org,code) {
    id: s64; @pg_primary_key @pg_default
    org: string;
    team_code: Pg.Nullable(s32);
    name: string;
}

/// Table public.channels.
Channel :: struct @pg_table(public.channels) @pg_has_many(messages:Message:channel:name) {
    /// citext, not null
    name: string; @pg_primary_key
    /// citext, not null
    topic: string; @pg_default
}

/// Table public.messages.
Message :: struct @pg_table(public.messages) @pg_belongs_to(source:channel:Channel:name) {
    /// bigint, not null
    id: s64; @pg_primary_key @pg_default
    /// citext, not null
    channel: string;
    /// citext[], not null
    labels: [] string; @pg_default
    /// inet, nullable
    host: Pg.Nullable(string);
}

/// Table public.badges.
Badge :: struct @pg_table(public.badges) @pg_has_many(awards:Award:channel,level:channel,level) {
    /// citext, not null
    channel: string; @pg_primary_key
    /// integer, not null
    level: s32; @pg_primary_key
    /// text, not null
    title: string;
}

/// Table public.awards.
Award :: struct @pg_table(public.awards) @pg_belongs_to(badge:channel,level:Badge:channel,level) {
    /// bigint, not null
    id: s64; @pg_primary_key @pg_default
    /// citext, not null
    channel: string;
    /// integer, not null
    level: s32;
}
