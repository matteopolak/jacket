#import "Basic";

main :: () {
    flag := type_info(bool).signed;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "type `Type_Info` has no member `signed`"
