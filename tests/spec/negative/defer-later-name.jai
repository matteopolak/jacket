// A deferred statement does not see a name declared after it.
early :: (n: int) {
    defer n += later;
    if n == 0 return;
    later := 2;
}

main :: () {
    early(0);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "unknown identifier `later`"
