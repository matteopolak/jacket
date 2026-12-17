// A constant declared inside nested `#if true` blocks is in before an `#if` that compares it with
// an inferred enum member: the `#if` picks the parameters of a later `#import "Basic"`, which no
// other import has loaded with other ones by then.
#import "Math";

Build :: enum u8 {
    DEBUG;
    SHIPPING;
}

#if true {
    #if true {
        BUILD :: Build.DEBUG;
    }
}

#if BUILD == .SHIPPING {
    #import "Basic"()(MEMORY_DEBUGGER = false);
} else {
    #import "Basic"()(MEMORY_DEBUGGER = true);
}

main :: () {
    assert(sin(0.0) == 0);
    print("ok\n");
}
// Ours: the order in which jaic loads modules and evaluates a static #if against module parameters
