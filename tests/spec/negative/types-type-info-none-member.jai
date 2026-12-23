// `#type_info_none` belongs to a struct or a procedure.
S :: struct {
    b: int #type_info_none;
}

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "goes on a struct or a procedure, not on a variable or a member"
