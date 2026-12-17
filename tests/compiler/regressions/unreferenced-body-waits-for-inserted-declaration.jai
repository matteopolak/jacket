// Bodies nothing calls are checked together, so one may use a name another declares into the
// file through `#insert,scope(...)`.
#import "Basic";

Top :: #code();

uses :: () -> int {
    g: Generated;
    g.value = 5;
    return g.value;
}

declares :: () {
    #insert,scope(Top) "Generated :: struct { value: int; }";
}

main :: () {
    print("ok\n");
}
// Cites: [@onelivesleft/jai-cookbook, compiling/generate_code_for_tags.jai:59]
