-- Keys and names that compare without regard to case; run.sh adds them for the ORM tests alone.
create extension citext;

create table channels (
    name citext primary key,
    topic citext not null default ''
);

create table messages (
    id bigserial primary key,
    channel citext not null references channels (name),
    labels citext[] not null default '{}',
    host inet
);

create table badges (
    channel citext not null,
    level int4 not null,
    title text not null,
    primary key (channel, level)
);

create table awards (
    id bigserial primary key,
    channel citext not null,
    level int4 not null,
    foreign key (channel, level) references badges (channel, level)
);

insert into channels values ('General', 'Everything'), ('random', '');
insert into messages (channel, labels) values ('general', '{News}'), ('GENERAL', default), ('Random', default);
insert into badges values ('General', 1, 'gold'), ('random', 1, 'tin');
insert into awards (channel, level) values ('GENERAL', 1), ('general', 1), ('random', 1);
