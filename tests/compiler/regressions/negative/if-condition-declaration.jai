// An `if` condition does not declare a name; only `while` takes one, as its loop's name. Public
// talks: Jonathan Blow, programming language Q&A, December 2022 (1:57:03), as
// docs/spec/statements/control-flow.md records; no corpus program writes `if name := ...`.
main :: () {
    if found := 3 {}
}

// test.mode: "check-fail"
// test.diagnostic_contains: "error[parse-if-declaration]: an `if` condition cannot declare `found`"
// Cites: [@jblow-2022-12-21-programming-language-q-december-2022, 1:57:03], [@jblow-stream-2021-11-30-documentapalooza-day-2, 3:12:25]
