// A `return` in code that a macro inserts, when the code was written in the caller, returns
// from the caller: the rest of the macro does not run, and pending defers do.
#import "Basic";

events: [..] string;

m :: (c: Code) #expand {
    defer array_add(*events, "macro defer");
    #insert c;
    array_add(*events, "after");
}

block_form :: () -> int {
    defer array_add(*events, "caller defer");
    m(#code {
        return 5;
    });

    return 1;
}

statement_form :: () -> int {
    m(#code return 6);
    return 1;
}

main :: () {
    assert(block_form() == 5);
    assert(events.count == 2);
    assert(events[0] == "macro defer");
    assert(events[1] == "caller defer");

    array_reset(*events);
    assert(statement_form() == 6);
    assert(events.count == 1);
    assert(events[0] == "macro defer");
}
// Cites: [@jblow-stream-2021-07-28-harvey-dent-can-we-trust-him-xjpdfu7zjyy, 0:47:42], [@raphael-luba-2026-05-14-compiler-bug-smashing-party-lq89ewxwmvk, 0:42:13]
