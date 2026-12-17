// `join(..parts, "/")` has two overloads in view: one whose variadic is the last parameter, which the
// extra argument would join to the spread, and one with a separator parameter after the variadic.
// Only the second takes the call; the first is not a rival that makes the call fail.
// Cites: [@jblow-2018-02-13-demo-arguments-after-varargs-array-bool, 0:07:08]
#import "Basic";

join :: (parts: ..string) -> string {
    return "variadic only";
}

join :: (inputs: ..string, separator := "") -> string {
    return "with separator";
}

main :: () {
    parts := string.["a", "b"];

    assert(join(..parts, "/") == "with separator");
    print("ok\n");
}
