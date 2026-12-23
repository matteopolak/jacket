// Spec conformance: docs/spec/basics/errors.md
#import "Basic";
#import "Compiler";

// A warning does not stop compilation: this report is informational and the program still builds.
#run compiler_report("an informational report", mode = .INFO);

// Overload matching is silent: a candidate that does not match is skipped, not reported, and
// the call takes the one that fits.
describe :: (n: int) -> string {
    return "int";
}

describe :: (s: string) -> string {
    return "string";
}

describe :: (b: bool) -> string {
    return "bool";
}

// Error values: procedures report errors by returning them, and a struct carries the details.
Parse_Error :: struct {
    position: int;
    reason: string;
}

parse_digits :: (text: string) -> int, Parse_Error, bool {
    value := 0;

    for i: 0..text.count - 1 { // jailint: allow(index_only_loop) a string has no element iteration
        c := text[i];

        if c < #char "0" || c > #char "9" {
            return 0, .{ position = i, reason = "not a digit" }, false;
        }

        value = value * 10 + (c - #char "0");
    }

    return value, .{}, true;
}

// A deferred `or_else`-style fallback reads the last value of the call.
parse_or :: (text: string, fallback: int) -> int {
    value, _, ok := parse_digits(text);

    if !ok return fallback;
    return value;
}

main :: () {
    assert(describe(1) == "int" && describe("x") == "string" && describe(true) == "bool");

    value, error, ok := parse_digits("1234");

    assert(ok && value == 1234 && error.reason.count == 0);

    value, error, ok = parse_digits("12x4");
    assert(!ok && error.position == 2 && error.reason == "not a digit");

    assert(parse_or("77", -1) == 77 && parse_or("7a", -1) == -1);

    // A divisor held in a variable is checked when the program runs, not when it compiles; a
    // nonzero divisor is fine.
    divisor := 4;

    assert(100 / divisor == 25);
}
