// An operator's name in `using,only` brings its overloads in.
#import "Basic";

using,only(.["+", "Vec"]) Shapes :: #import,dir "using-only-an-operator";

main :: () {
    a := Vec.{ 1 };
    b := a + a;
    print("%\n", b.x);
}

// test.stdout: "2\n"
// Ours: `using,only` takes operator names
