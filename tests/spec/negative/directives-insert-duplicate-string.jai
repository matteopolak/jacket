#import "Basic";

// Two inserted strings declare the same name in one scope.
#insert "Limit :: 1;";
#insert "Limit :: 2;";

main :: () {
    print("%\n", Limit);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`Limit` is already declared in this scope"
