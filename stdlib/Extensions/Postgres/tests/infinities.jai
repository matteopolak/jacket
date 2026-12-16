// test: skip_on(.WASM, reason = "needs Extensions/Io fibers, which wasm cannot run (no stack switching)")
// Both ends of each type are exported, as the server's `infinity` and `-infinity`.
#import "Basic";
#import "Extensions/Postgres";

main :: () {
    print("date % %\n", DATE_INFINITY, DATE_MINUS_INFINITY);
    print("timestamp % %\n", TIMESTAMP_INFINITY, TIMESTAMP_MINUS_INFINITY);
}

//= stdout
//| date 2147483647 -2147483648
//| timestamp 9223372036854775807 -9223372036854775808
//= stderr
