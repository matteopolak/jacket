create type format as enum ('hardback', 'paperback', 'audio');

create table members (
    id bigint generated always as identity primary key,
    name text not null,
    joined date not null default current_date
);

create table books (
    id bigint generated always as identity primary key,
    title text not null,
    author text not null,
    format format not null default 'paperback',
    subtitle text,
    details jsonb
);

create table loans (
    id bigint generated always as identity primary key,
    book_id bigint not null references books,
    member_id bigint not null references members,
    due date not null,
    returned date
);
