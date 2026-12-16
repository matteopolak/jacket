// The text inside #code must parse, even when the code never runs.
#import "Basic";

never_used :: #code 1 +;

main :: () {
    print("done\n");
}

// test.mode: "check-fail"
// test.diagnostic_contains: "expected expression, found `;`"
