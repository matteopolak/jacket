// An `if` ended by `;` has nothing to run.

main :: () {
    ready := true;
    if ready;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`if` has no body"
