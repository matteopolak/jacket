// Baking something that is not a procedure is an error.
#import "Basic";

LIMIT :: 10;

main :: () {
    baked := #bake_arguments LIMIT(x = 1);
    print("%\n", baked);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "#bake_arguments needs a single procedure or a polymorphic struct"
