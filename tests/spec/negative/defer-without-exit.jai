// A deferred statement is checked even when no exit ever runs it.
spin :: () {
    {
        defer missing_name();
        while true {}
    }
}

main :: () {
    if false spin();
}

// test.mode: "check-fail"
// test.diagnostic_contains: "unknown identifier `missing_name`"
