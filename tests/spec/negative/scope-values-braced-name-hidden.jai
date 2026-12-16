// A name that a braced #code declares is not visible after the insertion ends.
#import "Basic";

put :: (code: Code, where := #scope_caller) #expand {
    #insert,scope(where) code;
}

main :: () {
    put(#code { made := 1; });
    print("%\n", made);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "unknown identifier `made`"
