// Two `#as` members of the same type leave no single member to convert to (`,except` keeps
// their names from clashing).
Base :: struct {
    id: int;
}

Twice :: struct {
    using #as first: Base;
    using,except(id) #as second: Base;
}

take :: (b: *Base) {
}

main :: () {
    t: Twice;
    take(*t);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`Twice` has more than one member that converts to `Base`"
