// Page: docs/spec/macros/macros.md, "Return".
// A returned macro is applied during compilation, so a condition of the running program cannot
// choose it.

first :: (v: int) -> int #expand {
    return v;
}

second :: (v: int) -> int #expand {
    return v + 1;
}

pick :: (choice: bool) -> ((int) -> int) #expand {
    if choice return first;

    return second;
}

main :: () {
    value := pick(true)(1);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "a macro that returns a macro returns that same macro everywhere"
