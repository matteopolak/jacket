// A block constrains polymorph variables, so a procedure without any cannot carry one.
#import "Basic";

plain :: (a: int) -> int #modify {
    return true;
} {
    return a;
}

main :: () {
    plain(1);
}
