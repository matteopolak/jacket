#import "Basic";
#import "Extensions/System";
Io :: #import "Extensions/Io";
Pg :: #import "Extensions/Postgres";

MIGRATIONS :: #run Pg.load_migrations("db/migrations");

main :: () {
    Io.io_run(() {
        config, error := Pg.parse_config(environment_variable("DATABASE_URL"));
        db:, error = Pg.connect(config);

        if error.kind != .NONE {
            print("%\n", Pg.error_text(error));
            exit(1);
        }

        defer Pg.close(db);

        failure: Pg.Migration_Failure;
        applied, migrate_error := Pg.migrate_reporting(db, MIGRATIONS, *failure);

        if migrate_error.kind != .NONE {
            print("%\n", ifx failure.name then Pg.describe_failure(failure) else Pg.error_text(migrate_error));
            exit(1);
        }

        print("applied % migrations\n", applied);

        status, status_error := Pg.migration_status(db, MIGRATIONS);
        assert(status_error.kind == .NONE, "%", Pg.error_text(status_error));

        for status print("% %\n", it.name, it.state);
    });
}
