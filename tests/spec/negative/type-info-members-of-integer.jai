#import "Basic";

main :: () {
    m := type_info(int).members;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "type `Type_Info_Integer` has no member `members`"
