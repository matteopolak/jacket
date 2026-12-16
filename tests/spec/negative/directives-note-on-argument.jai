// The parser accepts notes on declarations, not on a call argument.
show :: (value: int) {
}

main :: () {
    show(1 @note);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "expected `)` in argument list, found `@note`"
