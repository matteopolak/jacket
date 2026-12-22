insert into members (name, joined) values ('Ada', '2025-01-10'), ('Grace', '2025-03-02');

insert into books (title, author, format, subtitle, details) values
    ('Kindred', 'Octavia Butler', 'paperback', null, '{"pages": 288, "tags": ["time travel"]}'),
    ('The Dispossessed', 'Ursula K. Le Guin', 'hardback', 'An Ambiguous Utopia', '{"pages": 387, "tags": ["anarchism"]}'),
    ('Piranesi', 'Susanna Clarke', 'audio', null, null);

insert into loans (book_id, member_id, due) values (2, 1, '2026-11-30');
