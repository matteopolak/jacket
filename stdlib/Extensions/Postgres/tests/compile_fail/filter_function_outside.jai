// test: skip_on(.WASM, reason = "needs Extensions/Io fibers, which wasm cannot run (no stack switching)") compile_fail("this has a meaning only as SQL")
// The filter functions are SQL inside `where`; called as Jai they have no result to give. Needs no
// server.
#import "Basic";
Pg :: #import "Extensions/Postgres";

main :: () {
    print("%\n", Pg.lower("Name"));
}
