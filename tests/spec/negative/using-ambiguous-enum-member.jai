// Two `using`s that bring in one name leave it with no meaning.

First :: enum { SHARED; }
Second :: enum { SHARED; }

main :: () {
    using First;
    using Second;

    value := SHARED;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "more than one `using` brings in that name"
