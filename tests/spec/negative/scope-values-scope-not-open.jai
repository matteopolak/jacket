#import "Basic";

// A made scope is open only while code is inserted into it: before that, nothing can be
// deferred to its end.
twice :: (body: Code) #expand {
    region :: #scope_make(#scope_parent(body));

    for 1..2 {
        close_later(region);
        #insert,scope(region) body;
    }
}

close_later :: (s: Scope) #expand {
    defer,scope(s) print(")");
}

main :: () {
    twice(#code {
        print("body");
    });
}

// test.mode: "check-fail"
// test.diagnostic_contains: "this scope is not open here"
