#import "Basic";

inner :: () #expand {
    `deep_name := 5;
}

outer :: () #expand {
    inner();
}

main :: () {
    outer();
    print("%\n", deep_name);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "unknown identifier `deep_name`"
