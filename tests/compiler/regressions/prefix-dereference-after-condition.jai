// A `(.*)` that follows a parenthesized condition is a prefix dereference starting the branch,
// not an argument list calling the condition.
#import "Basic";

main :: () {
    x := 5;
    p := *x;
    found := true;

    if (found && (p != null))(.*) p = 9;

    assert(x == 9);

    if found && (p != null)(.*) p = 11;

    assert(x == 11);

    if (x == 11)(.*) p = 13;
    else (.*) p = 1;

    assert(x == 13);
    print("ok\n");
}
// Cites: [@valigo-2026-05-19-world-not-ready-jai, 0:30:41], [@valigo-2025-02-02-jai-metaprogramming-detecting-implicit, 0:22:16]
