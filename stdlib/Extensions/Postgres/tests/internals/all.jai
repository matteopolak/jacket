// The files of module.jai, loaded into a test program: a test then calls what `#scope_module` hides
// from importers, such as the SQL the ORM writes and the reading of a query plan. A program file
// cannot declare `#module_parameters`, so they are constants here. TLS is off: these tests open no
// connection.
TLS :: false;
MIGRATIONS :: "db/migrations";
SCHEMA :: "db/schema.jai";
QUERY_CACHE :: "db/queries";
MIN_SERVER_VERSION :: 0;

#load "../../error.jai";
#load "../../config.jai";
#load "../../conninfo.jai";
#load "../../saslprep.jai";
#load "../../auth.jai";
#load "../../connection.jai";
#load "../../query.jai";
#load "../../statements.jai";
#load "../../copy.jai";
#load "../../codecs.jai";
#load "../../types.jai";
#load "../../pool.jai";
#load "../../pipeline.jai";
#load "../../notify.jai";
#load "../../listener.jai";
#load "../../trace.jai";
#load "../../migrate.jai";
#load "../../managed.jai";

#import "Basic";
#import "String";
#import "Math";
#import "File";
Text :: #import "Extensions/Text";
Io :: #import "Extensions/Io";
Json_Module :: #import "Extensions/Json";
Reflect :: #import "Extensions/Reflect";

#load "../../json_options.jai";

#if TLS {
    Tls :: #import "Extensions/Tls";
}

Random :: #import "internal/crypto/random";
Digest :: #import "Extensions/Digest";

#if OS != .WINDOWS {
    POSIX_Files :: #import "internal/bindings/posix/files";
    POSIX_Types :: #import "internal/bindings/posix/types";
}

Base64 :: #import "Base64";
System :: #import "System";
#import "Extensions/System";

#load "../../wire.jai";
#load "../../encoders.jai";
#load "../../startup.jai";
#load "../../tls_name.jai";
#load "../../scram.jai";
#load "../../sql_scan.jai";
#load "../../entry.jai";
#load "../../describe.jai";
#load "../../schema_databases.jai";
#load "../../resolve.jai";
#load "../../dotenv.jai";
#load "../../notes.jai";
#load "../../orm.jai";
#load "../../shape.jai";
#load "../../typed.jai";
#load "../../schema.jai";
#load "../../generate.jai";
#load "../../diff.jai";
