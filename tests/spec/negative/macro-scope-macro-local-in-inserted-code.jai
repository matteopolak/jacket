#import "Basic";

run_code :: (code: Code) #expand {
    secret := 100;
    #insert code;
}

main :: () {
    run_code(#code print("%\n", secret));
}

// test.mode: "check-fail"
// test.diagnostic_contains: "unknown identifier `secret`"
