#import "Basic";

Filename :: #type,isa string;
Fully_Pathed :: #type,isa Filename;

main :: () {
    f := cast(Fully_Pathed) 3;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "cannot cast s64 to Fully_Pathed"
