// A global constant cannot be initialised from a variable.
#import "Basic";

counter := 3;
LIMIT :: counter + 1;

main :: () {
    print("%\n", LIMIT);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "constant declaration needs a constant value, but `counter` is a variable"
