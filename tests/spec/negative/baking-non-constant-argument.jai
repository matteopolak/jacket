// A bake needs constant arguments; a runtime value is rejected.
#import "Basic";

fill :: ($N: int, value: int) -> int {
    return N + value;
}

main :: () {
    n := 4;
    baked := #bake_arguments fill(N = n);
    print("%\n", baked(1));
}
