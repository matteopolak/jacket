#import "Basic";

// jailint: allow(unused_varaible)
main :: () {
    x := 1; // jailint: allow(unused_variable, no_such_rule)
    print("hello\n");
}

// jailint: allow-file(everything)

/* jailint: allow(unused_variable) */
b :: () {
    y := 2; /* jailint: allow-file(all) */
}
