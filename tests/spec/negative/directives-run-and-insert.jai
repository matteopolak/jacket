// The compiler has no `#run_and_insert`; `#insert #run` does the same job.
generated :: #run_and_insert "value :: 1;";

main :: () {
}

// test.mode: "check-fail"
// test.diagnostic_contains: "directive `#run_and_insert` is not supported in this position"
