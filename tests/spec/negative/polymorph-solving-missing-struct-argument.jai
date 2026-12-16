// Leaving out a required argument of a polymorphic struct is an error.
#import "Basic";

Has_One_Default_One_Param :: struct(A: int, B: int = 2) {
    v: int;
}

main :: () {
    p2: Has_One_Default_One_Param;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "found a polymorphic struct"
