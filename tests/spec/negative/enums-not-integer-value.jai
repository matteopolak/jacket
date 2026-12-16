#import "Basic";

Rank :: enum {
    FIRST :: "one";
}

main :: () {
    r: Rank;
    print("%\n", r);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "enum value must be an integer constant, found constant \"one\" of type string"
