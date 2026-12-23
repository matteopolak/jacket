// When a macro declared the local, a note also points at the macro call.
#import "Basic";

declare_total :: () #expand {
    `total := 1;
}

main :: () {
    declare_total();
    show :: () { print("%\n", total); }
    show();
}

// test.mode: "check-fail"
// test.diagnostic_contains: "the macro that declares `total` is expanded here"
