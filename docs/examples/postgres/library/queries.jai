#import "Basic";
#import "Extensions/System";
Io :: #import "Extensions/Io";
Pg :: #import "Extensions/Postgres";

// `for` over rows looks for its `for_expansion` in this file's scope.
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

        list_books(db, "%Le Guin");
        lend(db, 3, 2);
        show_loans(db);
        show_book(db, 2);
        show_tags(db);
        long_titles(db);
        dashboard(db);
        extend_loans(db);
    });
}

list_books :: (db: *Pg.Connection, author: string) {
    rows, error := Pg.query(db, "select title, subtitle from books where author like %author");
    defer Pg.free(*rows);

    if error.kind != .NONE {
        print("%\n", Pg.error_text(error));
        return;
    }

    for rows {
        print("%", it.title);
        if !it.subtitle.null print(": %", it.subtitle.value);
        print("\n");
    }
}

lend :: (db: *Pg.Connection, book: s64, member: s64) {
    due := Pg.date_from_civil(2027, 1, 15);
    loan, error := Pg.query_one(
        db,
        "insert into loans (book_id, member_id, due) values (%book, %member, %due) returning id",
    );
    assert(error.kind == .NONE, "%", Pg.error_text(error));
    print("loan % created\n", loan.id);
}

show_loans :: (db: *Pg.Connection) {
    rows, error := Pg.query(db, #string SQL
        select b.title, m.name as borrower, l.due
          from books b
          left join loans l on l.book_id = b.id and l.returned is null
          left join members m on m.id = l.member_id
         order by b.id
SQL);
    defer Pg.free(*rows);
    assert(error.kind == .NONE, "%", Pg.error_text(error));

    for rows {
        if it.borrower.null {
            print("% is on the shelf\n", it.title);
        } else {
            print("% is with % until %\n", it.title, it.borrower.value, date_text(it.due.value));
        }
    }
}

date_text :: (date: Pg.Sql_Date) -> string {
    year, month, day := Pg.civil_from_date(date);
    return tprint("%-%-%", year, formatInt(month, minimum_digits = 2), formatInt(day, minimum_digits = 2));
}

// `select *` returns the table's struct from db/schema.jai.
show_book :: (db: *Pg.Connection, id: s64) {
    book, found, error := Pg.query_opt(db, "select * from books where id = %id");
    assert(error.kind == .NONE, "%", Pg.error_text(error));

    if found describe(book);
}

describe :: (book: Book) {
    details := book.details;
    print("% (%), % pages\n", book.title, book.format, details.value.value.pages);
}

Tagged :: struct {
    title: string;
    details: Pg.Nullable(Pg.Sql_Json(Book_Tags));
}

Book_Tags :: struct {
    tags: [] string;
}

show_tags :: (db: *Pg.Connection) {
    rows, error := Pg.query_as(Tagged, db, "select title, details from books order by id");
    defer Pg.free(*rows);
    assert(error.kind == .NONE, "%", Pg.error_text(error));

    for rows {
        if !it.details.null print("%: %\n", it.title, it.details.value.value.tags);
    }
}

long_titles :: (db: *Pg.Connection) {
    total := 0;
    error: Pg.Pg_Error;
    for Pg.stream(db, *error, "select title from books", batch = 100) total += it.title.count;
    assert(error.kind == .NONE, "%", Pg.error_text(error));
    print("% bytes of titles\n", total);
}

dashboard :: (db: *Pg.Connection) {
    pipeline := Pg.begin_pipeline(db);
    defer Pg.end_pipeline(pipeline);

    books := Pg.queue(pipeline, "select count(*) as n from books");
    renamed := Pg.queue_execute(pipeline, "update members set name = upper(name)");

    counted, count_error := Pg.take(pipeline, books);
    defer Pg.free(*counted);
    changed, change_error := Pg.take(pipeline, renamed);
    assert(count_error.kind == .NONE && change_error.kind == .NONE);

    for counted print("% books, % members renamed\n", it.n, changed);
}

extend_loans :: (db: *Pg.Connection) {
    changed, error := Pg.execute(db, "update loans set due = due + 7 where returned is null");
    assert(error.kind == .NONE, "%", Pg.error_text(error));

    latest, latest_error := Pg.query_scalar(db, "select max(due) from loans");
    assert(latest_error.kind == .NONE);

    print("% loans extended, the last is due %\n", changed, date_text(latest.value));
}
