// Baking something that is not a procedure is an error.
#import "Basic";

LIMIT :: 10;

main :: () {
    baked := #bake_arguments LIMIT(x = 1);
    print("%\n", baked);
}
