// A string literal is a `*u8` where one is wanted, so it agrees with a `*u8` in the other
// branch of an `ifx`, whichever comes first (ostef/Vk-Engine's "Add Component" button).
//
// Ours: jaic's own regression
#import "Basic";

name :: () -> *u8 {
    return "called".data;
}

NAMED :: "named";

check :: (chosen: bool) {
    a := ifx chosen then name() else "literal";
    b := ifx chosen then "literal" else name();
    c := ifx chosen then name() else NAMED;

    assert(type_of(a) == *u8 && type_of(b) == *u8 && type_of(c) == *u8);
    assert(to_string(a) == ifx chosen then "called" else "literal");
    assert(to_string(b) == ifx chosen then "literal" else "called");
    assert(to_string(c) == ifx chosen then "called" else "named");
}

main :: () {
    check(true);
    check(false);

    folded := ifx false then name() else "folded";
    assert(type_of(folded) == *u8 && to_string(folded) == "folded");
}
