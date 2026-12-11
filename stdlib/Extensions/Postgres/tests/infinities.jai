// Both ends of each type are exported, as the server's `infinity` and `-infinity`.
#import "Basic";
#import "Extensions/Postgres";

main :: () {
    print("date % %\n", DATE_INFINITY, DATE_MINUS_INFINITY);
    print("timestamp % %\n", TIMESTAMP_INFINITY, TIMESTAMP_MINUS_INFINITY);
}
