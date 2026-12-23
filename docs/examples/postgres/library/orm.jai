#import "Basic";
#import "Extensions/System";
Io :: #import "Extensions/Io";
Pg :: #import "Extensions/Postgres";

using Pg;

#load "db/schema.jai";

MIGRATIONS :: #run Pg.load_migrations("db/migrations");

main :: () {
    Io.io_run(() {
        config, error := Pg.parse_config(environment_variable("DATABASE_URL"));
        db:, error = Pg.connect(config);

        if error.kind != .NONE {
            print("%\n", Pg.error_text(error));
            return;
        }

        defer Pg.close(db);

        _, error = Pg.migrate(db, MIGRATIONS);
        assert(error.kind == .NONE, "%", Pg.error_text(error));

        changes(db);
        filters(db);
        search(db, .{ null = true });
        search(db, Pg.some(cast(s64) 2));
        relations(db);
        loops(db);
        bulk(db);
    });
}

changes :: (db: *Pg.Connection) {
    due := Pg.date_from_civil(2027, 1, 15);
    loan, error := Pg.insert(db, Loan.{ book_id = 3, member_id = 2, due = due });
    assert(error.kind == .NONE, "%", Pg.error_text(error));

    moved, update_error := Pg.update(db, Loan, set = #code it.due = it.due + 14, where = #code it.id == loan.id);
    removed, delete_error := Pg.delete(db, Member, where = #code it.name == "Nobody");
    assert(update_error.kind == .NONE && delete_error.kind == .NONE);

    print("inserted loan %, extended %, removed %\n", loan.id, moved, removed);
}

filters :: (db: *Pg.Connection) {
    wanted := "%the%";
    books, error := Pg.select(db, Book, where = #code Pg.ilike(it.title, wanted) || it.format == .audio, order_by = #code it.title);
    defer Pg.free(*books);
    assert(error.kind == .NONE, "%", Pg.error_text(error));

    for books print("%\n", it.title);

    min_pages := 300;
    long, long_error := Pg.select(db, Book, where = #code it.details.pages > min_pages && Pg.has_key(it.details, "tags"), fields = "title, author");
    defer Pg.free(*long);
    assert(long_error.kind == .NONE, "%", Pg.error_text(long_error));

    for long print("% by %\n", it.title, it.author);
}

search :: (db: *Pg.Connection, member: Pg.Nullable(s64)) {
    loans, error := Pg.select(db, Loan, where = #code Pg.if_some(member, #code it.member_id == member), order_by = #code it.id);
    defer Pg.free(*loans);
    assert(error.kind == .NONE, "%", Pg.error_text(error));

    for loans print(" loan %", it.id);
    print("\n");
}

relations :: (db: *Pg.Connection) {
    reader := "Ada";
    loans, error := Pg.select(db, Loan, where = #code it.member.name == reader);
    defer Pg.free(*loans);
    assert(error.kind == .NONE, "%", Pg.error_text(error));

    all := Pg.fetch_all(*loans, temp);
    books, books_error := Pg.load_one(db, all, "book");
    defer Pg.free(*books);
    assert(books_error.kind == .NONE, "%", Pg.error_text(books_error));

    for books.items if !it.null print("% has %\n", reader, it.value.title);
}

loops :: (db: *Pg.Connection) {
    error: Pg.Pg_Error;

    for Pg.each(db, Loan, *error, order_by = #code it.id) {
        print("% borrowed % ", it.member.name, it.book.title);
        print("(due back %)\n", date_text(it.due));
    }

    for Pg.each(db, Member, *error, order_by = #code it.id) {
        print("%:", it.name);
        for loan: it.loans print(" book %", loan.book_id);
        print("\n");
    }

    assert(error.kind == .NONE, "%", Pg.error_text(error));
}

bulk :: (db: *Pg.Connection) {
    readers := Member.[.{ name = "Edsger" }, .{ name = "Barbara" }];
    stored, error := Pg.copy_many(db, readers);
    assert(error.kind == .NONE, "%", Pg.error_text(error));

    Line :: struct {
        id: s64;
        name: string;
    }

    copied, copy_error := Pg.copy_out(db, "copy (select id, name from members order by id) to stdout (format binary)", Line);
    defer Pg.free(*copied);
    assert(copy_error.kind == .NONE, "%", Pg.error_text(copy_error));

    print("stored %, now % members, the last is %\n", stored, copied.rows.count, copied.rows[copied.rows.count - 1].name);
}

date_text :: (date: Pg.Sql_Date) -> string {
    year, month, day := Pg.civil_from_date(date);
    return tprint("%-%-%", year, formatInt(month, minimum_digits = 2), formatInt(day, minimum_digits = 2));
}
