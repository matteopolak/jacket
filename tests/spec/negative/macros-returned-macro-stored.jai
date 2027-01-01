// Page: docs/spec/macros/macros.md, "Restrictions and errors".
// A macro that a macro returns is still a macro: it cannot be stored in a variable.

pick :: () -> ((int) -> int) #expand {
    doubled :: (v: int) -> int #expand {
        return v * 2;
    }

    return doubled;
}

main :: () {
    stored := pick();
}

// test.mode: "check-fail"
// test.diagnostic_contains: "macro `doubled` cannot be used as a procedure value"
