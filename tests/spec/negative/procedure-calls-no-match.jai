// A call that matches no procedure is reported.
#import "Basic";

f :: (a: int) -> int {
    return a;
}

main :: () {
    g :: #procedure_of_call f("s");
    h := g;
}
