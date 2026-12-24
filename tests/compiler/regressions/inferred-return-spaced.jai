// A named result's `:=` may be written `: =`, as in every other declaration.
#import "Basic";

f :: () -> (y: = "s", z: int = 2) {
    return;
}

g :: () -> y: = 5, ok: bool {
    return ok = true;
}

main :: () {
    a, b := f();
    c, d := g();
    print("% % % %\n", a, b, c, d);
}

// test.stdout: "s 2 5 true\n"
// Ours: `: =` and `:=` are the same pair of tokens
